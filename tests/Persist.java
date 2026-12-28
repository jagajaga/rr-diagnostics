// Optional macOS interoperability check with the published Claude Persist desktop JARs.
import java.io.File;
import java.nio.file.Files;
import java.util.Map;
import kotlinx.serialization.json.JsonObject;
import kotlinx.serialization.json.JsonElementKt;
import me.jagajaga.persist.desktop.hands.*;

public final class Persist {
    static final String NAME = "rr-diagnostics-persist";

    static String call(LocalMcp client, String tool, String action) {
        var input = new JsonObject(action == null ? Map.of() :
            Map.of("action", JsonElementKt.JsonPrimitive(action)));
        var response = client.call(NAME, tool, input, () -> false);
        if (response.getError()) throw new AssertionError(response.getText());
        return response.getText();
    }

    public static void main(String[] args) throws Exception {
        var home = new File(System.getProperty("user.home"));
        var client = new LocalMcp(new McpConfig(home), StdioMcp::new);
        try {
            if (!client.list().getText().contains(NAME)) throw new AssertionError("Missing server");
            var list = client.tools(NAME).getText();
            for (var tool : new String[]{"coverage", "request_session", "diagnose_session", "module_evidence"})
                if (!list.contains("- " + tool + ":")) throw new AssertionError(tool);
            var usb = client.call(NAME, "collect_usb", new JsonObject(
                Map.of("wait_seconds", JsonElementKt.JsonPrimitive(1))), () -> false);
            if (usb.getError() || !usb.getText().contains("\"active_commands\":false")
                    || !usb.getText().contains("\"vehicle_verified\":false")
                    || usb.getText().contains("/dev/")) throw new AssertionError("Unexpected USB report");
            System.out.println("Claude Persist desktop USB metadata check passed");
            boolean closed = false;
            if (!usb.getText().contains("reference_layout_only")) {
                var denied = client.call(NAME, "request_session", new JsonObject(
                    Map.of("action", JsonElementKt.JsonPrimitive("board"))), () -> false);
                if (!denied.getError() || !denied.getText().contains("collect_usb"))
                    throw new AssertionError("Missing inventory guard: " + denied.getText());
                if (!call(client, "coverage", null).contains("\"state\":\"idle\""))
                    throw new AssertionError("Unexpected local request");
                Files.createFile(home.toPath().resolve("board-denied"));
                System.out.println("Claude Persist rejected board request without a matching adapter");
            } else {
                var board = call(client, "request_session", "board");
                if (!board.contains("\"waiting\"")) throw new AssertionError(board);
                Files.writeString(home.toPath().resolve("board.json"), board);
                for (int i = 0; i < 100; i++) {
                    var state = call(client, "coverage", null);
                    if (state.contains("\"operator_capture\":true") || state.contains("\"board\":"))
                        throw new AssertionError("Unexpected data on pending or declined request");
                    if (state.contains("\"closed\"")) {
                        closed = true;
                        break;
                    }
                    Thread.sleep(50);
                }
                if (!closed) throw new AssertionError("Mac did not decline the matching board request");
                System.out.println("Claude Persist board request and decline with no log access passed");
            }
            var recording = call(client, "request_session", "timeline");
            if (!recording.contains("\"waiting\"")) throw new AssertionError(recording);
            Files.writeString(home.toPath().resolve("timeline.json"), recording);
            closed = false;
            for (int i = 0; i < 100; i++) {
                var state = call(client, "coverage", null);
                if (state.contains("\"operator_capture\":true") || state.contains("\"raw_can\":true"))
                    throw new AssertionError("Unexpected access during timeline review");
                if (state.contains("\"closed\"")) {
                    closed = true;
                    break;
                }
                Thread.sleep(50);
            }
            if (!closed) throw new AssertionError("Mac did not decline the matching recording request");
            System.out.println("Claude Persist dual CAN request and decline with no snapshot access passed");
            var pending = call(client, "request_session", "current");
            if (!pending.contains("\"waiting\"")) throw new AssertionError(pending);
            Files.writeString(home.toPath().resolve("pending.json"), pending);
            for (int i = 0; i < 100; i++) {
                if (call(client, "coverage", null).contains("\"ready\"")) break;
                Thread.sleep(50);
            }
            var report = call(client, "diagnose_session", null);
            if (!report.contains("\"synthetic\":true") || !report.contains("\"uds_source_count\":4")
                    || !report.contains("\"network_evidence\"")) throw new AssertionError("Wrong report");
            var page = client.call(NAME, "module_evidence", new JsonObject(Map.of(
                "offset", JsonElementKt.JsonPrimitive(0), "source", JsonElementKt.JsonPrimitive("hs0 18DAF110"))), () -> false);
            if (page.getError() || !page.getText().contains("P132B-22") || page.getText().contains("ms0 "))
                throw new AssertionError("Wrong per-module results");
            System.out.println("Claude Persist isolated PCM evidence passed");
            call(client, "request_session", "release");
            if (!call(client, "coverage", null).contains("\"operator_capture\":false"))
                throw new AssertionError("Still attached");
            System.out.println("Claude Persist desktop discovery, tool listing, approval, report and release passed");
        } finally {
            client.closeAll();
        }
    }
}
