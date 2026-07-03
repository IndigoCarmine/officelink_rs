# Refreshes external links in all open LibreOffice Writer documents.
#
# Run with LibreOffice's bundled Python (which ships the `uno` module) while
# soffice is listening: soffice --accept="socket,host=localhost,port=2002;urp;"
#
# Usage: python - <host> <port>   (script fed via stdin by officelink-server)
# Prints the number of refreshed documents on success; exits 2 when no UNO
# listener is reachable, 1 on other errors.
import sys

try:
    import uno
    from com.sun.star.connection import NoConnectException
except ImportError:
    print("uno module not available in this Python", file=sys.stderr)
    sys.exit(3)

host, port = sys.argv[1], sys.argv[2]
local = uno.getComponentContext()
resolver = local.ServiceManager.createInstanceWithContext(
    "com.sun.star.bridge.UnoUrlResolver", local
)
try:
    ctx = resolver.resolve(
        "uno:socket,host=%s,port=%s;urp;StarOffice.ComponentContext" % (host, port)
    )
except NoConnectException:
    print("no UNO listener at %s:%s" % (host, port), file=sys.stderr)
    sys.exit(2)

desktop = ctx.ServiceManager.createInstanceWithContext(
    "com.sun.star.frame.Desktop", ctx
)
count = 0
components = desktop.Components.createEnumeration()
while components.hasMoreElements():
    doc = components.nextElement()
    try:
        if not doc.supportsService("com.sun.star.text.TextDocument"):
            continue
    except Exception:
        continue
    # XLinkUpdate: re-reads every linked graphic/section from its source URL.
    doc.updateLinks()
    try:
        # XRefreshable: force a repaint so the new bytes become visible.
        doc.refresh()
    except Exception:
        pass
    count += 1

print(count)
