/* OfficeLink Word add-in: listens on a local WebSocket for update pushes
 * from the officelink app and replaces the matching inline pictures.
 *
 * Message shapes mirror crates/officelink-server/src/protocol.rs — keep the
 * two in sync. */

// Connection candidates, tried in order until one opens. wss:// is required on
// macOS (WKWebView blocks a plain ws:// from this https taskpane as mixed
// content); ws://127.0.0.1 is the fallback for Windows WebView2, which treats
// loopback as a potentially-trustworthy origin. The server listens with one
// scheme at a time, so whichever the app is serving is the one that opens.
const WS_URLS = ["wss://localhost:17818", "ws://127.0.0.1:17818"];
const ALT_PREFIX = "OFFICELINK:";
const RECONNECT_MAX_MS = 15000;

interface HelloMessage {
  type: "hello";
  server: string;
  version: number;
}

interface UpdatedMessage {
  type: "updated";
  object_id: string;
  seq: number;
  url: string;
  width_px: number;
  height_px: number;
  base64: string;
}

type ServerMessage = HelloMessage | UpdatedMessage;

let reconnectDelay = 500;
// Which candidate in WS_URLS to try next. Once a connection opens we pin to
// that one; until then we rotate so a blocked scheme doesn't trap us.
let urlIndex = 0;
let everConnected = false;

Office.onReady((info) => {
  if (info.host !== Office.HostType.Word) {
    setStatus("unsupported host", false);
    return;
  }
  connect();
});

function connect(): void {
  const url = WS_URLS[urlIndex];
  setStatus("connecting…", false);
  const socket = new WebSocket(url);

  socket.onopen = () => {
    reconnectDelay = 500;
    everConnected = true;
    setStatus("connected", true);
  };

  socket.onmessage = (event) => {
    let msg: ServerMessage;
    try {
      msg = JSON.parse(event.data as string) as ServerMessage;
    } catch {
      log(`ignoring malformed message`);
      return;
    }
    if (msg.type === "hello") {
      log(`server ${msg.server} (protocol v${msg.version})`);
    } else if (msg.type === "updated") {
      void applyUpdate(msg);
    }
  };

  socket.onclose = () => {
    // Before the first successful connect, alternate candidates so we settle
    // on whichever scheme the app is actually serving.
    if (!everConnected) {
      urlIndex = (urlIndex + 1) % WS_URLS.length;
    }
    setStatus("disconnected — retrying", false);
    setTimeout(connect, reconnectDelay);
    reconnectDelay = Math.min(reconnectDelay * 2, RECONNECT_MAX_MS);
  };

  socket.onerror = () => {
    socket.close();
  };
}

/** Replaces every inline picture whose alt text carries this object's tag,
 * preserving the user's sizing and the tag itself.
 *
 * Known limitations (documented in docs/VERIFICATION.md): floating
 * (anchored) pictures are not inline pictures and are not matched; pictures
 * inside headers/footers are not covered by document.body. Replacing a
 * picture that is an INCLUDEPICTURE field result removes the field — pushes
 * keep working, but the F9 fallback is lost for that image. */
async function applyUpdate(msg: UpdatedMessage): Promise<void> {
  const tag = ALT_PREFIX + msg.object_id;
  try {
    await Word.run(async (context) => {
      const pictures = context.document.body.inlinePictures;
      pictures.load("items/altTextDescription,items/width,items/height");
      await context.sync();

      let replaced = 0;
      for (const pic of pictures.items) {
        const alt = pic.altTextDescription ?? "";
        if (alt !== tag && !alt.startsWith(tag + " ")) {
          continue;
        }
        const { width, height } = pic;
        const fresh = pic.insertInlinePictureFromBase64(
          msg.base64,
          Word.InsertLocation.replace
        );
        fresh.altTextDescription = alt;
        fresh.width = width;
        fresh.height = height;
        replaced++;
      }
      await context.sync();
      log(`${msg.object_id} seq ${msg.seq}: replaced ${replaced} picture(s)`);
    });
  } catch (error) {
    log(`update failed for ${msg.object_id}: ${String(error)}`);
  }
}

function setStatus(text: string, connected: boolean): void {
  const el = document.getElementById("status");
  if (el) {
    el.textContent = text;
    el.className = connected ? "connected" : "disconnected";
  }
}

function log(text: string): void {
  const list = document.getElementById("log");
  if (!list) {
    return;
  }
  const item = document.createElement("li");
  item.textContent = `${new Date().toLocaleTimeString()} ${text}`;
  list.prepend(item);
  while (list.childElementCount > 50) {
    list.lastElementChild?.remove();
  }
}
