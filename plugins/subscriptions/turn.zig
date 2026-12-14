const std = @import("std");
const p = @import("protocol.zig");
const get = p.get;
const text = p.text;
const eq = p.eq;
const Value = p.Value;

pub const Turn = struct {
    ctx: p.Context,
    session: []const u8,
    created: i64,
    size: usize = 0,
    answer: std.ArrayList(u8) = .empty,

    pub fn update(self: *Turn, params: Value) !void {
        if (!eq(text(get(params, "sessionId")), self.session)) return;
        const update_value = get(params, "update");
        const kind = text(get(update_value, "sessionUpdate"));
        for ([_]Value{ params, update_value }) |source| {
            const replay = get(get(get(source, "_meta"), "kiro"), "replay");
            if (replay == .bool and replay.bool) return;
        }
        if (eq(kind, "tool_call") or eq(kind, "tool_call_update")) return error.AccessDenied;
        if (eq(kind, "config_option_update")) {
            const option = try @import("catalog.zig").modelOption(update_value);
            if (option != .null and !eq(text(get(option, "currentValue")), self.ctx.request.model)) return error.ModelUnavailable;
        }
        if (!self.ctx.out.submitted or !eq(kind, "agent_message_chunk")) return;
        const content = get(update_value, "content");
        if (!eq(text(get(content, "type")), "text") or get(content, "text") != .string) return error.InvalidResponse;
        const delta = text(get(content, "text"));
        if (delta.len == 0) return;
        self.size += delta.len;
        if (self.size > p.max_reply) return error.StreamTooLong;
        if (!self.ctx.request.stream) return self.answer.appendSlice(self.ctx.a, delta);
        const first = !self.ctx.out.started;
        if (first) try self.chunk(.{ .role = "assistant", .content = delta }, null) else try self.chunk(.{ .content = delta }, null);
    }

    fn chunk(self: *Turn, delta: anytype, reason: ?[]const u8) !void {
        try self.ctx.out.event(.{
            .id = self.session,
            .object = "chat.completion.chunk",
            .model = self.ctx.request.model,
            .created = self.created,
            .choices = .{.{ .index = 0, .delta = delta, .finish_reason = reason }},
        });
    }

    pub fn finish(self: *Turn, result: Value) !void {
        const stop = text(get(result, "stopReason"));
        const reason: []const u8 = if (eq(stop, "end_turn")) "stop" else if (eq(stop, "max_tokens") or eq(stop, "max_turn_requests")) "length" else if (eq(stop, "refusal")) "content_filter" else return error.InterruptedResponse;
        if (self.size == 0) return error.InvalidResponse;
        if (self.ctx.request.stream) {
            try self.chunk(p.empty, reason);
            return self.ctx.out.done();
        }
        try self.ctx.out.success(.{
            .id = self.session,
            .object = "chat.completion",
            .model = self.ctx.request.model,
            .created = self.created,
            .choices = .{.{ .index = 0, .message = .{ .role = "assistant", .content = self.answer.items }, .finish_reason = reason }},
        });
    }
};
