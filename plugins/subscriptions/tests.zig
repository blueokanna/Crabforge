const std = @import("std");
const t = std.testing;
const Io = std.Io;
const p = @import("protocol.zig");
const api = @import("api.zig");
const Catalog = @import("catalog.zig").Catalog;
const Client = @import("acp.zig").Client;
const Turn = @import("turn.zig").Turn;
const usage = @import("usage.zig");
const runtime = @import("runtime.zig");

fn includes(bytes: []const u8, expected: []const u8) bool {
    return std.mem.indexOf(u8, bytes, expected) != null;
}

test "ACP discovery handles grouped options, invalid IDs and legacy selectors" {
    var arena = std.heap.ArenaAllocator.init(t.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    const session = try p.parse(a,
        \\{"configOptions":[{"type":"select","category":"model","id":"pick","currentValue":"a","options":[{"options":[{"value":"a","name":"First"},{"value":"a"},{"value":"../x"}]},{"value":"group/b"}]}]}
    );
    const catalog = try Catalog.read(a, session, null);
    try t.expectEqualStrings("pick", catalog.config.?);
    try t.expectEqualStrings("First", p.text(p.get(catalog.labels, "a")));
    try t.expectEqual(2, catalog.models.items.len);
    try t.expect(catalog.has("group/b"));
    try t.expect(!catalog.has("../x"));
    const legacy = try Catalog.read(a, try p.parse(a,
        \\{"models":{"currentModelId":"one","availableModels":[{"modelId":"one"},{"modelId":"two"}]}}
    ), null);
    try t.expect(legacy.config == null and legacy.has("two"));
    try t.expectError(error.NoCatalog, Catalog.read(a, .null, null));
}

test "OpenCode allowlist needs both CLI availability and explicit zero prices including cache" {
    var arena = std.heap.ArenaAllocator.init(t.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    const acp = try p.parse(a,
        \\{"configOptions":[{"id":"model","type":"select","options":[{"value":"opencode/good"},{"value":"opencode/paid-free"},{"value":"opencode/unknown"},{"value":"opencode/cache"},{"value":"opencode/decision"},{"value":"opencode-go/good"},{"value":"other/good"}]}]}
    );
    const response = try p.parse(a,
        \\{"data":[
        \\{"owned_by":"opencode","type":"chat","id":"good","cost":{"text":{"input":{"price":0.0,"cache":{"read":0}},"output":{"price":0}}}},
        \\{"owned_by":"opencode","type":"chat","id":"paid-free","cost":{"text":{"input":{"price":0},"output":{"price":1}}}},
        \\{"owned_by":"opencode","type":"chat","id":"unknown","cost":{"text":{"input":{"price":0}}}},
        \\{"owned_by":"opencode","type":"chat","id":"cache","cost":{"text":{"input":{"price":0,"cache":{"write":1}},"output":{"price":0}}}},
        \\{"owned_by":"opencode","type":"decision","id":"decision","cost":{"text":{"input":{"price":0},"output":{"price":0}}}},
        \\{"owned_by":"opencode","type":"chat","id":"absent","cost":{"text":{"input":{"price":0},"output":{"price":0}}}}
        \\]}
    );
    const result = try Catalog.read(a, acp, response);
    try t.expect(!api.isFree(try p.parse(a,
        \\{"owned_by":"opencode","type":"chat","cost":{"text":{"input":{"price":0,"long_context":{"price":3}},"output":{"price":0}}}}
    )));
    try t.expectEqual(1, result.models.items.len);
    try t.expectEqualStrings("opencode/good", result.models.items[0]);
    try t.expectEqual(0, p.get(p.get(result.rates, "opencode/good"), "rate").integer);
    try t.expectError(error.InvalidResponse, Catalog.read(a, acp, p.Value.null));
    try t.expectError(error.NoCatalog, Catalog.read(a, acp, try p.parse(a, "{\"data\":[]}")));
}

test "ACP filters replay, reasoning, user echo and foreign sessions, cancels permissions and streams deltas" {
    const frames =
        \\{"jsonrpc":"2.0","method":"session/request_permission","params":{},"id":"auth"}
        \\{"jsonrpc":"2.0","method":"fs/read_text_file","params":{},"id":8}
        \\{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"other","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"SECRET"}}}}
        \\{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"SECRET"}}}}
        \\{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","_meta":{"kiro":{"replay":true}},"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"SECRET"}}}}
        \\{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"SECRET"}}}}
        \\{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"hello"}}}}
        \\{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":" world"}}}}
        \\{"jsonrpc":"2.0","id":1,"result":{"stopReason":"end_turn"}}
    ;
    for ([_]bool{ true, false }) |stream| {
        var arena = std.heap.ArenaAllocator.init(t.allocator);
        defer arena.deinit();
        const a = arena.allocator();
        var env = p.Env.init(a);
        var gateway = Io.Writer.Allocating.init(a);
        var out = p.Output{ .writer = &gateway.writer };
        const ctx = p.Context{ .io = t.io, .a = a, .env = &env, .root = "", .runtime = "", .op = .complete, .request = .{ .json = .null, .model = "model", .stream = stream }, .out = &out };
        var turn = Turn{ .ctx = ctx, .session = "s", .created = 123 };
        var source = Io.Reader.fixed(frames);
        var buffer: [22]u8 = undefined;
        var reader = source.limited(.unlimited, &buffer);
        var sent = Io.Writer.Allocating.init(a);
        var client = Client{ .a = a, .writer = &sent.writer, .reader = &reader.interface };
        const result = try client.call("session/prompt", p.empty, &turn);
        try t.expectEqual(stream, out.started);
        try t.expect(includes(sent.written(), "cancelled") and includes(sent.written(), "-32601"));
        try t.expect(!includes(gateway.written(), "[DONE]"));
        try turn.finish(result);
        try t.expect(!includes(gateway.written(), "SECRET"));
        try t.expect(includes(gateway.written(), "\"status\":200"));
        if (stream) {
            try t.expect(includes(gateway.written(), "\"content\":\"hello\""));
            try t.expect(includes(gateway.written(), "\"content\":\" world\""));
            try t.expect(std.mem.endsWith(u8, gateway.written(), "data: [DONE]\n\n"));
        } else try t.expect(includes(gateway.written(), "hello world"));
    }
}

test "model switches and cancelled ACP replies never terminate as successful streams" {
    var arena = std.heap.ArenaAllocator.init(t.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    var env = p.Env.init(a);
    var gateway = Io.Writer.Allocating.init(a);
    var out = p.Output{ .writer = &gateway.writer };
    const ctx = p.Context{ .io = t.io, .a = a, .env = &env, .root = "", .runtime = "", .op = .complete, .request = .{ .json = .null, .model = "chosen", .stream = true }, .out = &out };
    var turn = Turn{ .ctx = ctx, .session = "s", .created = 123 };
    try t.expectError(error.InvalidResponse, turn.finish(try p.parse(a, "{\"stopReason\":\"end_turn\"}")));
    try turn.update(try p.parse(a,
        \\{"sessionId":"s","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"partial"}}}
    ));
    try t.expectError(error.ModelUnavailable, turn.update(try p.parse(a,
        \\{"sessionId":"s","update":{"sessionUpdate":"config_option_update","configOptions":[{"type":"select","id":"model","currentValue":"fallback"}]}}
    )));
    try t.expectError(error.InterruptedResponse, turn.finish(try p.parse(a, "{\"stopReason\":\"cancelled\"}")));
    try t.expect(out.started and !includes(gateway.written(), "[DONE]"));
}

test "RPC failures cannot be confused with valid login or a complete reply" {
    var arena = std.heap.ArenaAllocator.init(t.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    for ([_]struct { []const u8, anyerror }{
        .{ "{\"jsonrpc\":\"2.0\",\"id\":1,\"error\":{\"code\":-32000}}", error.SignInRequired },
        .{ "{\"jsonrpc\":\"2.0\",\"id\":1,\"error\":{\"code\":-32009,\"data\":{\"status\":429}}}", error.QuotaExhausted },
        .{ "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{}}", error.InvalidResponse },
        .{ "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{},\"error\":{}}", error.InvalidResponse },
        .{ "", error.InterruptedResponse },
    }) |sample| {
        var source = Io.Reader.fixed(sample[0]);
        var sent = Io.Writer.Allocating.init(a);
        var client = Client{ .a = a, .reader = &source, .writer = &sent.writer };
        try t.expectError(sample[1], client.call("session/new", p.empty, null));
    }
}

test "API streaming preserves usage and never synthesizes a terminal event" {
    const delta = "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\r\n\r\n";
    const tail = "data: {\"choices\":[],\"usage\":{\"total_tokens\":7}}\n\ndata: [DONE]\n\n";
    var arena = std.heap.ArenaAllocator.init(t.allocator);
    defer arena.deinit();
    var full = Io.Reader.fixed(": ping\n\n" ++ delta ++ tail);
    var writer = Io.Writer.Allocating.init(arena.allocator());
    var out = p.Output{ .writer = &writer.writer };
    try api.stream(&full, &out);
    try t.expect(includes(writer.written(), "\"total_tokens\":7"));
    try t.expect(std.mem.endsWith(u8, writer.written(), "data: [DONE]\n\n"));
    for ([_][]const u8{ delta, delta ++ "data: {\"error\":{\"message\":\"secret\"}}\n\n", "data: [DONE]\n\n" }) |bad| {
        var source = Io.Reader.fixed(bad);
        var dest = Io.Writer.Allocating.init(arena.allocator());
        var response = p.Output{ .writer = &dest.writer };
        if (api.stream(&source, &response)) return error.ExpectedFailure else |_| {}
        try t.expect(!includes(dest.written(), "[DONE]") and !includes(dest.written(), "secret"));
    }
}

test "credential routing keeps API issuers separate and CLI environment scoped" {
    var parent = p.Env.init(t.allocator);
    defer parent.deinit();
    try t.expectError(error.SignInRequired, api.Credentials.read(&parent));
    try parent.put("ZCODE_MODEL", "my-model");
    try parent.put("ZAI_API_KEY", "example");
    try t.expectEqualStrings("https://api.z.ai/api/paas/v4/", (try api.Credentials.read(&parent)).base);
    try parent.put("ZHIPU_API_KEY", "example");
    try t.expectError(error.InvalidCredentials, api.Credentials.read(&parent));
    _ = parent.swapRemove("ZAI_API_KEY");
    try t.expectEqualStrings("https://open.bigmodel.cn/api/paas/v4/", (try api.Credentials.read(&parent)).base);
    try parent.put("ZHIPU_API_KEY", "bad\r\nheader");
    try t.expectError(error.InvalidCredentials, api.Credentials.read(&parent));
    try parent.put("QODER_PERSONAL_ACCESS_TOKEN", "fixture");
    try parent.put("CODEBUDDY_API_KEY", "fixture");
    try parent.put("NODE_OPTIONS", "override");
    var child = try runtime.childEnv(t.allocator, &parent, .qoder, "profile");
    defer child.deinit();
    try t.expectEqualStrings("profile", child.get("HOME").?);
    try t.expect(child.contains("QODER_PERSONAL_ACCESS_TOKEN"));
    try t.expect(!child.contains("ZHIPU_API_KEY") and !child.contains("CODEBUDDY_API_KEY") and !child.contains("NODE_OPTIONS"));
}

test "only advertised Kiro account credit reports produce quota windows" {
    var arena = std.heap.ArenaAllocator.init(t.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    try t.expect(!usage.advertised(.null));
    try t.expect(usage.advertised(try p.parse(a,
        \\{"agentCapabilities":{"_meta":{"kiro":{"extensionMethods":["_kiro/account/getUsage"]}}}}
    )));
    const report = try p.parse(a,
        \\{"nextDateReset":1800000000000,"usageBreakdownList":[{"resourceType":"CREDIT","usageLimit":200,"currentUsage":50,"currentUsageWithPrecision":50.5}]}
    );
    const credits = try usage.quotas(a, report);
    try t.expectEqual(1, credits.len);
    try t.expectEqual(74.75, credits[0].remaining_percent);
    try t.expectEqual(1800000000, credits[0].reset_at.?);
    try t.expectEqual(0, (try usage.quotas(a, try p.parse(a,
        \\{"usagePercentage":95,"usageBreakdownList":[{"resourceType":"CREDIT","usageLimit":0,"currentUsage":100}]}
    ))).len);
}

test "the ABI rejects invalid prompts and never allows account failover after submission" {
    var arena = std.heap.ArenaAllocator.init(t.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    const request = try p.Request.read(a, .complete,
        \\{"model":"m","messages":[{"role":"user","content":"one"},{"role":"user","content":"two"}]}
    );
    try t.expectError(error.InvalidRequest, request.prompt());
    try t.expectError(error.InvalidRequest, p.Request.read(a, .complete, "{\"model\":\"..\",\"messages\":[]}"));
    try t.expectError(error.InvalidResponse, api.verifyTokenizer(try p.parse(a, "{\"usage\":{}}")));
    try api.verifyTokenizer(try p.parse(a, "{\"id\":\"test\",\"usage\":{\"prompt_tokens\":1}}"));
    try t.expect(p.validModel("vendor/模型"));
    for ([_][]const u8{ "a/./b", "a//b", "bad\x7f", "bad\u{80}", "\u{a0}name", "name\u{3000}" }) |id| try t.expect(!p.validModel(id));
    for ([_]bool{ false, true }) |submitted| {
        var dest = Io.Writer.Allocating.init(a);
        var out = p.Output{ .writer = &dest.writer, .submitted = submitted };
        try out.reject(.kiro, error.QuotaExhausted);
        try t.expectEqual(!submitted, includes(dest.written(), "\"retryable\":true"));
        try t.expectError(error.InterruptedResponse, out.reject(.kiro, error.InterruptedResponse));
    }
}
