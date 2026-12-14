const std = @import("std");
const Io = std.Io;
pub const Value = std.json.Value;
pub const Allocator = std.mem.Allocator;
pub const Env = std.process.Environ.Map;
pub const Provider = enum { workbuddy, zcode, qoder, trae, kiro, opencode_zen_free };
pub const Operation = enum { login, logout, inspect, complete };
pub const empty = struct {}{};
pub const max_reply = 32 * 1024 * 1024;

pub fn get(v: Value, key: []const u8) Value {
    return if (v == .object) v.object.get(key) orelse .null else .null;
}

pub fn text(v: Value) []const u8 {
    return if (v == .string) v.string else "";
}

pub fn items(v: Value) []const Value {
    return if (v == .array) v.array.items else &.{};
}

pub fn eq(left: []const u8, right: []const u8) bool {
    return std.mem.eql(u8, left, right);
}

// The scanner validates JSON syntax. Borrow unescaped strings and bound the tree
// before allocating containers or handing it to the recursive JSON writer.
const Json = struct {
    scanner: std.json.Scanner,
    a: Allocator,
    remaining: usize = 65_536,
    result_arena: ?Allocator,
    allocation: std.json.Scanner.AllocWhen = .alloc_if_needed,

    fn next(self: *Json) !std.json.Token {
        const token = try self.scanner.nextAllocMax(self.a, self.allocation, max_reply);
        if (self.scanner.stackHeight() > 64) return error.InvalidResponse;
        return token;
    }

    fn value(self: *Json, token: std.json.Token) (std.json.Scanner.AllocError || error{InvalidResponse})!Value {
        if (self.remaining == 0) return error.InvalidResponse;
        self.remaining -= 1;
        switch (token) {
            .null => return .null,
            .true, .false => return .{ .bool = token == .true },
            inline .string, .allocated_string => |s| return .{ .string = s },
            inline .number, .allocated_number => |s| {
                if (s.len > 128) return error.InvalidResponse;
                const n = Value.parseFromNumberSlice(s);
                // A positive tariff may underflow f64. Never round it down to free.
                if (n == .float and n.float == 0) {
                    for (s) |c| switch (c) {
                        'e', 'E' => break,
                        '1'...'9' => return .{ .number_string = s },
                        else => {},
                    };
                }
                return n;
            },
            .array_begin => {
                var array = std.json.Array.init(self.a);
                while (true) {
                    const item = try self.next();
                    if (item == .array_end) return .{ .array = array };
                    try array.append(try self.value(item));
                }
            },
            .object_begin => {
                var object = Value{ .object = .empty };
                while (true) {
                    const key: []const u8 = switch (try self.next()) {
                        .object_end => return object,
                        inline .string, .allocated_string => |s| s,
                        else => return error.InvalidResponse,
                    };
                    const slot = try object.object.getOrPut(self.a, key);
                    if (slot.found_existing) return error.InvalidResponse;
                    // Only an RPC result must outlive both the input pipe and the frame arena.
                    const scratch = self.a;
                    const allocation = self.allocation;
                    if (self.result_arena != null and self.scanner.stackHeight() == 1 and eq(key, "result")) {
                        self.a = self.result_arena.?;
                        self.allocation = .alloc_always;
                    }
                    slot.value_ptr.* = try self.value(try self.next());
                    self.a = scratch;
                    self.allocation = allocation;
                }
            },
            else => return error.InvalidResponse,
        }
    }
};

/// The input and arena must outlive the returned value.
pub fn parse(a: Allocator, bytes: []const u8) !Value {
    return parseFrame(a, bytes, null);
}

pub fn parseFrame(a: Allocator, bytes: []const u8, result_arena: ?Allocator) !Value {
    var json = Json{ .a = a, .scanner = .initCompleteInput(a, bytes), .result_arena = result_arena };
    defer json.scanner.deinit();
    const result = json.value(json.next() catch return error.InvalidResponse) catch return error.InvalidResponse;
    if ((json.next() catch return error.InvalidResponse) != .end_of_document) return error.InvalidResponse;
    return result;
}

pub fn validModel(id: []const u8) bool {
    if (id.len == 0 or id.len > 256) return false;
    var codepoints = (std.unicode.Utf8View.init(id) catch return false).iterator();
    var first = true;
    while (codepoints.nextCodepoint()) |c| {
        switch (c) {
            0...31, 127...159 => return false,
            ' ', 0xa0, 0x1680, 0x2000...0x200a, 0x2028, 0x2029, 0x202f, 0x205f, 0x3000 => if (first or codepoints.i == id.len) return false,
            else => {},
        }
        first = false;
    }
    var parts = std.mem.splitScalar(u8, id, '/');
    while (parts.next()) |part| if (part.len == 0 or eq(part, ".") or eq(part, "..")) return false;
    return true;
}

pub const max_frame = 4 * 1024 * 1024;

pub const Budget = struct {
    bytes: usize,
    lines: usize,

    pub fn read(self: *Budget, r: *Io.Reader, a: Allocator) !?[]const u8 {
        if (self.lines == 0 or self.bytes == 0) return error.StreamTooLong;
        const bytes = try line(r, a, @min(max_frame, self.bytes)) orelse return null;
        self.lines -= 1;
        self.bytes -= bytes.len + 1;
        return bytes;
    }
};

fn line(r: *Io.Reader, a: Allocator, limit: usize) !?[]const u8 {
    const bytes = r.takeDelimiter('\n') catch |err| switch (err) {
        error.ReadFailed => return err,
        error.StreamTooLong => {
            var spill = Io.Writer.Allocating.init(a);
            _ = try r.streamDelimiterLimit(&spill.writer, '\n', .limited(limit));
            if (r.bufferedLen() != 0) r.toss(1);
            return spill.written();
        },
    } orelse return null;
    if (bytes.len >= limit) return error.StreamTooLong;
    return bytes;
}

pub const Request = struct {
    json: Value,
    raw: []const u8 = "",
    model: []const u8 = "",
    stream: bool = false,

    pub fn read(a: Allocator, operation: Operation, bytes: []const u8) !Request {
        const json = parse(a, bytes) catch return error.InvalidRequest;
        if (json != .object) return error.InvalidRequest;
        if (operation != .complete) return .{ .json = json };
        const model = text(get(json, "model"));
        const stream = get(json, "stream");
        if (!validModel(model) or items(get(json, "messages")).len == 0 or
            (json.object.contains("stream") and stream != .bool)) return error.InvalidRequest;
        return .{ .json = json, .raw = bytes, .model = model, .stream = stream == .bool and stream.bool };
    }

    pub fn prompt(self: Request, a: Allocator) ![]const u8 {
        const messages = items(get(self.json, "messages"));
        if (messages.len != 1 or !eq(text(get(messages[0], "role")), "user")) return error.InvalidRequest;
        for ([_][]const u8{ "tools", "functions", "tool_choice", "function_call" }) |key| {
            if (get(self.json, key) != .null) return error.InvalidRequest;
        }
        const content = text(get(messages[0], "content"));
        var it = (try std.unicode.Utf8View.init(content)).iterator();
        while (it.nextCodepoint()) |c| switch (c) {
            0...32, 0x85, 0xa0, 0x1680, 0x2000...0x200b, 0x2028, 0x2029, 0x202f, 0x205f, 0x3000, 0xfeff => continue,
            '/', '!' => return std.mem.concat(a, u8, &.{ "User message:\n", content }),
            else => return content,
        };
        return error.InvalidRequest;
    }
};

pub const Output = struct {
    writer: *Io.Writer,
    started: bool = false,
    submitted: bool = false,
    retry_after: ?u32 = null,

    pub fn beginSubmission(self: *Output) !void {
        if (self.submitted or self.started) return error.AlreadySubmitted;
        // Even a failed write may have delivered the prompt to the provider.
        self.submitted = true;
    }

    pub fn head(self: *Output, status: u16) !void {
        if (self.started) return error.InvalidResponse;
        self.started = true;
        const retryable = !self.submitted and switch (status) {
            401, 403, 429, 503 => true,
            else => false,
        };
        try self.jsonLine(.{ .version = 1, .status = status, .retryable = retryable, .retry_after = self.retry_after });
        try self.writer.flush();
    }

    pub fn jsonLine(self: *Output, value: anytype) !void {
        try std.json.Stringify.value(value, .{}, self.writer);
        try self.writer.writeByte('\n');
    }

    pub fn success(self: *Output, body: anytype) !void {
        try self.head(200);
        try self.jsonLine(body);
    }

    pub fn event(self: *Output, value: anytype) !void {
        if (!self.started) try self.head(200);
        try self.writer.writeAll("data: ");
        try self.jsonLine(value);
        try self.writer.writeByte('\n');
        try self.writer.flush();
    }

    pub fn done(self: *Output) !void {
        if (!self.started) return error.InvalidResponse;
        try self.writer.writeAll("data: [DONE]\n\n");
    }

    pub fn reject(self: *Output, provider: Provider, err: anyerror) !void {
        if (self.started) return error.InterruptedResponse;
        const detail: struct { u16, []const u8 } = switch (err) {
            error.InvalidRequest, error.InvalidInvocation => .{ 400, "Check the adapter command, account directory and Chat request format." },
            error.InvalidCredentials => .{ 400, "Set ZCODE_MODEL and exactly one standard ZAI_API_KEY or ZHIPU_API_KEY." },
            error.SignInRequired => .{ 401, switch (provider) {
                .workbuddy => "Sign in with WorkBuddy Code or supply CODEBUDDY_API_KEY for your edition, then connect.",
                .qoder => "Run qoder login or supply QODER_PERSONAL_ACCESS_TOKEN, then connect.",
                .trae => "Sign in with traecli or supply TRAECLI_PERSONAL_ACCESS_TOKEN during connection.",
                .kiro => "Run kiro-cli login in a terminal, then connect the CLI profile.",
                .opencode_zen_free => "Check the OpenCode CLI account and free model availability, then connect.",
                .zcode => "Check the standard API key and connect again. ZCode desktop credentials cannot be used.",
            } },
            error.AccessDenied => .{ 403, "Access denied by the official provider or CLI." },
            error.ModelUnavailable => .{ 403, "The selected model is unavailable for this account." },
            error.QuotaExhausted => .{ 429, "The provider reported a rate or usage limit." },
            error.CliUnavailable => .{ 503, "Check the absolute path and version of the official CLI executable." },
            error.NoCatalog => .{ 503, "The official client reported no usable model selector. Check your CLI version and sign-in." },
            error.UpstreamUnavailable => .{ 503, "The provider is currently unavailable." },
            error.Timeout => .{ 504, "The official client or service timed out." },
            error.RequestRejected => .{ 400, "The provider rejected the model or request parameters." },
            else => .{ 502, "The official client or service did not return a complete, valid response." },
        };
        try self.head(detail[0]);
        try self.jsonLine(.{ .@"error" = .{ .message = detail[1] } });
    }
};

pub fn failure(status: i64) anyerror {
    return switch (status) {
        400, 422 => error.RequestRejected,
        401 => error.SignInRequired,
        403 => error.AccessDenied,
        429 => error.QuotaExhausted,
        500...599 => error.UpstreamUnavailable,
        else => error.InvalidResponse,
    };
}

pub const Context = struct {
    io: Io,
    a: Allocator,
    env: *const Env,
    root: []const u8,
    runtime: []const u8,
    op: Operation,
    request: Request,
    out: *Output,
};
