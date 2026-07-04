/* OfficeLink PowerPoint add-in: listens on a local WebSocket for update pushes
 * from the officelink app and refills the matching tagged shapes.
 *
 * Message shapes mirror crates/officelink-server/src/protocol.rs — keep the
 * two in sync. Connection handling matches addin/word/src/taskpane.ts. */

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
  if (info.host !== Office.HostType.PowerPoint) {
    setStatus("unsupported host", false);
    return;
  }
  if (!Office.context.requirements.isSetSupported("PowerPointApi", "1.8")) {
    setStatus("PowerPointApi 1.8 required", false);
    log("this PowerPoint build lacks ShapeFill.setImage (PowerPointApi 1.8)");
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

/** Refills every shape whose alt text carries this object's tag with the fresh
 * PNG, preserving the shape's position, size, and the tag itself.
 *
 * PowerPoint's JS API has no in-place picture replace and no addImage, so the
 * linked object is modelled as a shape (typically a rectangle) whose fill is
 * the image — `ShapeFill.setImage` swaps it (PowerPointApi 1.8). Plain pasted
 * pictures are not fillable this way; see README. */
async function applyUpdate(msg: UpdatedMessage): Promise<void> {
  const tag = ALT_PREFIX + msg.object_id;
  try {
    await PowerPoint.run(async (context) => {
      const slides = context.presentation.slides;
      slides.load("items");
      await context.sync();

      // Collect matching shapes across every slide, then refill in one sync.
      const matches: PowerPoint.Shape[] = [];
      for (const slide of slides.items) {
        const shapes = slide.shapes;
        shapes.load("items/altTextDescription");
        await context.sync();
        for (const shape of shapes.items) {
          const alt = shape.altTextDescription ?? "";
          if (alt === tag || alt.startsWith(tag + " ")) {
            matches.push(shape);
          }
        }
      }

      for (const shape of matches) {
        shape.fill.setImage(msg.base64);
      }
      await context.sync();
      log(`${msg.object_id} seq ${msg.seq}: refilled ${matches.length} shape(s)`);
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
