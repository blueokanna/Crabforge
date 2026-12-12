const std = @import("std");
const Io = std.Io;
const Value = std.json.Value;
const Environment = std.process.Environ.Map;
const eql = std.mem.eql;

pub const frame_limit = 4 * 1024 * 1024;
const pipe_buffer_size = 16 * 1024;
const app_dir = "antigravity-cli";
const log_sink = if (@import("builtin").os.tag == .windows) "NUL" else "/dev/null";
const settings =
    \\{"auth":{"type":"oauth-personal"},"toolPermission":"strict",
    \\"permissions":{"deny":["read_file(*)","write_file(*)","read_url(*)","write_url(*)",
    \\"execute_url(*)","download_url(*)","command(*)","unsandboxed(*)","mcp(*)"]}}
;
const agent =
    \\---
    \\name: crabforge
    \\description: Respond to API client messages
    \\mainAgent: true
    \\subagent: false
    \\tools: [send_message]
    \\skills: []
    \\mcpServers: []
    \\inheritMcp: false
    \\inheritCustomizations: false
    \\commandExecutionPolicy: "off"
    \\---
    \\Respond to the API client's messages. The client performs its own tools. Use only the supplied conversation.
;

pub fn field(value: Value, key: []const u8) Value {
    return if (value == .object) value.object.get(key) orelse .null else .null;
}

pub fn text(value: Value) []const u8 {
    return if (value == .string) value.string else "";
}

pub fn items(value: Value) []const Value {
    return if (value == .array) value.array.items else &.{};
}

pub fn is(value: Value, expected: []const u8) bool {
    return value == .string and eql(u8, value.string, expected);
}

pub fn parse(allocator: std.mem.Allocator, bytes: []const u8) !Value {
    return std.json.parseFromSliceLeaky(Value, allocator, bytes, .{ .allocate = .alloc_always });
}

pub fn failure(message: []const u8) ?anyerror {
    if (std.mem.indexOf(u8, message, "User location is not supported") != null or
        std.mem.indexOf(u8, message, "UNSUPPORTED_LOCATION") != null or
        std.mem.indexOf(u8, message, "Your location is not eligible for this service") != null or
        std.mem.indexOf(u8, message, "not currently available in your location") != null) return error.UnsupportedLocation;
    if (std.mem.indexOf(u8, message, "Authentication required") != null or
        std.mem.indexOf(u8, message, "Authentication expired") != null or
        std.mem.indexOf(u8, message, "UNAUTHENTICATED") != null) return error.SignInRequired;
    if (std.mem.indexOf(u8, message, "RESOURCE_EXHAUSTED") != null or
        std.mem.indexOf(u8, message, "Individual quota reached") != null or
        std.mem.indexOf(u8, message, "Third-party quota reached") != null or
        std.mem.indexOf(u8, message, "Your AI credits balance is too low") != null) return error.QuotaExhausted;
    if (std.mem.indexOf(u8, message, "PERMISSION_DENIED") != null or
        std.mem.indexOf(u8, message, "You do not have a valid license of this product") != null) return error.AccessDenied;
    if (std.mem.indexOf(u8, message, "INVALID_ARGUMENT") != null) return error.InvalidArgument;
    return null;
}

fn rpcFailure(rpc_error: Value) anyerror {
    const data = field(rpc_error, "data");
    const nested = field(data, "error");
    var found: ?anyerror = null;
    for ([_]Value{
        field(nested, "reason"),  field(data, "reason"),
        field(nested, "message"), field(data, "message"),
        data,                     field(rpc_error, "message"),
        field(nested, "status"),  field(data, "status"),
    }) |value| {
        const err = failure(text(value)) orelse continue;
        if (err == error.UnsupportedLocation) return err;
        if (found == null) found = err;
    }
    return found orelse error.AcpRejected;
}

fn applyAllProxy(env: *Environment) !void {
    const lower = env.get("all_proxy") orelse "";
    const proxy = if (lower.len != 0) lower else env.get("ALL_PROXY") orelse return;
    if (proxy.len == 0) return;
    for ([_]struct { lower: []const u8, upper: []const u8 }{
        .{ .lower = "http_proxy", .upper = "HTTP_PROXY" },
        .{ .lower = "https_proxy", .upper = "HTTPS_PROXY" },
    }) |key| {
        const lower_value: []const u8 = env.get(key.lower) orelse "";
        const upper_value: []const u8 = env.get(key.upper) orelse "";
        if (lower_value.len == 0 and upper_value.len == 0) {
            try env.put(key.upper, proxy);
        }
    }
}

fn childEnvironment(allocator: std.mem.Allocator, parent: *const Environment, home: []const u8, profile: []const u8) !Environment {
    var env = Environment.init(allocator);
    errdefer env.deinit();
    for ([_][]const u8{
        "PATH",            "SystemRoot",               "WINDIR",     "TEMP",        "TMP",        "TMPDIR",
        "LANG",            "LC_ALL",                   "LC_CTYPE",   "DISPLAY",     "XAUTHORITY", "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY",  "NO_PROXY",
        "http_proxy",      "https_proxy",              "all_proxy",  "no_proxy",
    }) |key| {
        if (parent.get(key)) |value| try env.put(key, value);
    }
    try env.put("HOME", home);
    if (@import("builtin").os.tag == .windows) try env.put("USERPROFILE", home);
    try env.put("GEMINI_HOME", profile);
    try env.put("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1");
    try env.put("AGY_ADC_AUTH", "false");
    try env.put("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
    try applyAllProxy(&env);
    return env;
}

pub const Runtime = struct {
    io: Io,
    allocator: std.mem.Allocator,
    env: *Environment,
    executable: []const u8,
    profile: []const u8,
    workspace: []const u8,

    pub fn init(io: Io, allocator: std.mem.Allocator, parent: *const Environment, executable: []const u8, root: []const u8) !Runtime {
        const home = try std.fs.path.join(allocator, &.{ root, "home" });
        const profile = try std.fs.path.join(allocator, &.{ home, ".gemini" });
        const app = try std.fs.path.join(allocator, &.{ profile, app_dir });
        const workspace = try std.fs.path.join(allocator, &.{ root, "workspace" });
        const agent_dir = try std.fs.path.join(allocator, &.{ workspace, ".agents", "agents", "crabforge" });
        try prepareSettings(io, allocator, app);
        try writeConfig(io, agent_dir, "agent.md", agent);
        const env = try allocator.create(Environment);
        errdefer allocator.destroy(env);
        env.* = try childEnvironment(allocator, parent, home, profile);
        errdefer env.deinit();
        if (@import("builtin").os.tag == .windows) try @import("windows_proxy.zig").apply(allocator, env);
        return .{ .io = io, .allocator = allocator, .env = env, .executable = executable, .profile = profile, .workspace = workspace };
    }

    pub fn deinit(self: Runtime) void {
        self.env.deinit();
        self.allocator.destroy(self.env);
    }

    fn prepareSettings(io: Io, allocator: std.mem.Allocator, path: []const u8) !void {
        const bytes = Io.Dir.cwd().readFileAlloc(io, try std.fs.path.join(allocator, &.{ path, "settings.json" }), allocator, .limited(1024 * 1024)) catch |err| switch (err) {
            error.FileNotFound => settings,
            else => return err,
        };
        var document = try parse(allocator, bytes);
        if (document != .object) return error.InvalidSettings;
        const required = try parse(allocator, settings);
        for (required.object.keys(), required.object.values()) |key, value| {
            try document.object.put(allocator, key, value);
        }
        const updated = try std.json.Stringify.valueAlloc(allocator, document, .{});
        if (!eql(u8, bytes, updated)) try writeConfig(io, path, "settings.json", updated);
    }

    fn writeConfig(io: Io, path: []const u8, name: []const u8, contents: []const u8) !void {
        const permissions: Io.Dir.Permissions = if (@import("builtin").os.tag == .windows) .default_dir else .fromMode(0o700);
        var directory = try Io.Dir.cwd().createDirPathOpen(io, path, .{ .permissions = permissions });
        defer directory.close(io);
        const file_permissions: Io.File.Permissions = if (@import("builtin").os.tag == .windows) .default_file else .fromMode(0o600);
        var file = try directory.createFileAtomic(io, name, .{ .replace = true, .permissions = file_permissions });
        defer file.deinit(io);
        try file.file.writeStreamingAll(io, contents);
        try file.replace(io);
    }

    fn spawn(self: Runtime, argv: []const []const u8, stdin: std.process.SpawnOptions.StdIo) !std.process.Child {
        return std.process.spawn(self.io, .{
            .argv = argv,
            .cwd = .{ .path = self.workspace },
            .environ_map = self.env,
            .stdin = stdin,
            .stdout = .pipe,
            .stderr = .ignore,
            .create_no_window = true,
        });
    }

    pub fn open(self: Runtime) !Client {
        var child = self.spawn(&.{ self.executable, "acp", "--gemini-dir", self.profile, "--app-data-dir", app_dir, "--agent", "crabforge", "--sandbox", "--disable-telemetry", "--include-default-customizations=false", "--log-file", log_sink }, .pipe) catch return error.AgyUnavailable;
        errdefer child.kill(self.io);
        const buffer = try self.allocator.alloc(u8, pipe_buffer_size);
        return .{
            .runtime = self,
            .child = child,
            .input = child.stdin.?,
            .output = child.stdout.?.readerStreaming(self.io, buffer),
        };
    }

    pub fn usage(self: Runtime) !Value {
        const Result = union(enum) { report: anyerror!Value, timeout: Io.Cancelable!void };
        var queue: [2]Result = undefined;
        var race = Io.Select(Result).init(self.io, &queue);
        defer race.cancelDiscard();
        try race.concurrent(.timeout, Io.sleep, .{ self.io, .fromSeconds(8), .awake });
        try race.concurrent(.report, readUsage, .{self});
        return switch (try race.await()) {
            .report => |report| report,
            .timeout => error.UsageUnavailable,
        };
    }

    fn readUsage(self: Runtime) !Value {
        var child = try self.spawn(&.{ self.executable, "--gemini_dir", self.profile, "--agent", "crabforge", "--sandbox", "--log-file", log_sink, "-p", "/usage", "--output-format", "json", "--print-timeout", "7s" }, .ignore);
        defer child.kill(self.io);
        var buffer: [8192]u8 = undefined;
        var reader = child.stdout.?.readerStreaming(self.io, &buffer);
        const bytes = try reader.interface.allocRemaining(self.allocator, .limited(1024 * 1024));
        const term = try child.wait(self.io);
        if (term != .exited or term.exited != 0) return error.UsageUnavailable;
        return parse(self.allocator, bytes);
    }
};

pub const Client = struct {
    runtime: Runtime,
    child: std.process.Child,
    input: Io.File,
    output: Io.File.Reader,
    next_id: i64 = 0,

    pub fn close(self: *Client) void {
        if (self.child.id != null) self.child.kill(self.runtime.io);
    }

    pub fn initialize(self: *Client) !Value {
        const result = try self.call("initialize", .{
            .protocolVersion = 1,
            .clientInfo = .{ .name = "crabforge-antigravity", .version = "1.0.0" },
            .clientCapabilities = .{ .auth = .{ .terminal = true } },
        });
        const protocol = field(result, "protocolVersion");
        const version = text(field(field(result, "agentInfo"), "version"));
        if (protocol != .integer or protocol.integer != 1 or !supportedVersion(version)) return error.IncompatibleAgy;
        return result;
    }

    pub fn authenticate(self: *Client, method: []const u8) !void {
        _ = try self.call("authenticate", .{ .methodId = method });
    }

    pub fn session(self: *Client) !Value {
        return self.call("session/new", .{ .cwd = self.runtime.workspace, .mcpServers = [_]Value{} });
    }

    pub fn call(self: *Client, method: []const u8, params: anytype) !Value {
        return self.exchange(method, params, "", null);
    }

    fn send(self: *Client, frame: anytype) !void {
        var buffer: [8192]u8 = undefined;
        var writer = self.input.writerStreaming(self.runtime.io, &buffer);
        try std.json.Stringify.value(frame, .{}, &writer.interface);
        try writer.interface.writeByte('\n');
        try writer.interface.flush();
    }

    pub fn exchange(self: *Client, method: []const u8, params: anytype, session_id: []const u8, sink: ?Sink) !Value {
        self.next_id += 1;
        try self.send(.{ .jsonrpc = "2.0", .id = self.next_id, .method = method, .params = params });
        var frame_memory = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer frame_memory.deinit();
        while (try readFrame(&self.output.interface, frame_memory.allocator(), frame_limit)) |line| {
            defer _ = frame_memory.reset(.{ .retain_with_limit = 64 * 1024 });
            // Notifications are consumed before the next pipe read. Only the result
            // returned to the caller needs strings owned by the operation's arena.
            const frame = std.json.parseFromSliceLeaky(Value, frame_memory.allocator(), line, .{}) catch return error.InvalidAcpFrame;
            if (!is(field(frame, "jsonrpc"), "2.0")) return error.InvalidAcpFrame;
            const id = field(frame, "id");
            const request = text(field(frame, "method"));
            if (request.len != 0) {
                if (id != .null) {
                    if (eql(u8, request, "session/request_permission")) {
                        try self.send(.{ .jsonrpc = "2.0", .id = id, .result = .{ .outcome = .{ .outcome = "cancelled" } } });
                    } else {
                        try self.send(.{ .jsonrpc = "2.0", .id = id, .@"error" = .{ .code = -32601, .message = "client capability unavailable" } });
                    }
                } else if (sink) |output| {
                    if (eql(u8, request, "session/update")) {
                        const update_params = field(frame, "params");
                        const update = field(update_params, "update");
                        const content = field(update, "content");
                        if (is(field(update_params, "sessionId"), session_id) and
                            is(field(update, "sessionUpdate"), "agent_message_chunk") and
                            is(field(content, "type"), "text"))
                        {
                            try output.write(output.context, text(field(content, "text")));
                        }
                    }
                }
                continue;
            }
            if (id != .integer or id.integer != self.next_id) continue;
            const rpc_error = field(frame, "error");
            if (rpc_error != .null) return rpcFailure(rpc_error);
            // Parse the matched result into storage that outlives this frame.
            const result = field(try parse(self.runtime.allocator, line), "result");
            if (result == .null and (frame != .object or !frame.object.contains("result"))) return error.InvalidAcpFrame;
            return result;
        }
        return error.AcpClosed;
    }
};

fn readFrame(reader: *Io.Reader, arena: std.mem.Allocator, limit: usize) !?[]const u8 {
    const line = reader.takeDelimiter('\n') catch |err| switch (err) {
        error.ReadFailed => return err,
        error.StreamTooLong => {
            var bytes = Io.Writer.Allocating.init(arena);
            _ = reader.streamDelimiterLimit(&bytes.writer, '\n', .limited(limit)) catch |cause| switch (cause) {
                error.StreamTooLong => return error.InvalidAcpFrame,
                else => return cause,
            };
            if (reader.bufferedLen() != 0) reader.toss(1);
            return bytes.written();
        },
    } orelse return null;
    if (line.len >= limit) return error.InvalidAcpFrame;
    return line;
}

pub const Sink = struct {
    context: *anyopaque,
    write: *const fn (*anyopaque, []const u8) anyerror!void,
};

test "ACP reads short and fragmented frames with a bounded spill buffer" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    var source = Io.Reader.fixed("ok\n123456789\r\nabcdefghijk\n");
    var buffer: [4]u8 = undefined;
    var input = source.limited(.unlimited, &buffer);
    try std.testing.expectEqualStrings("ok", (try readFrame(&input.interface, arena.allocator(), 11)).?);
    try std.testing.expectEqualStrings("123456789\r", (try readFrame(&input.interface, arena.allocator(), 11)).?);
    try std.testing.expectError(error.InvalidAcpFrame, readFrame(&input.interface, arena.allocator(), 11));
    var tail = Io.Reader.fixed("unterminated");
    input = tail.limited(.unlimited, &buffer);
    try std.testing.expectEqualStrings("unterminated", (try readFrame(&input.interface, arena.allocator(), 16)).?);
    try std.testing.expectEqual(@as(?[]const u8, null), try readFrame(&input.interface, arena.allocator(), 16));
}

fn supportedVersion(version: []const u8) bool {
    const parsed = std.SemanticVersion.parse(version) catch return false;
    return parsed.order(.{ .major = 1, .minor = 5, .patch = 18 }) != .lt;
}

pub fn sessionId(session: Value) ![]const u8 {
    const id = text(field(session, "sessionId"));
    if (id.len == 0 or id.len > 256) return error.InvalidAcpSession;
    return id;
}

pub fn modelOption(session: Value) !Value {
    for (items(field(session, "configOptions"))) |option| {
        if (is(field(option, "type"), "select") and (is(field(option, "category"), "model") or is(field(option, "id"), "model"))) return option;
    }
    return error.ModelSelectorUnavailable;
}

pub const Model = struct { id: []const u8, name: []const u8 };

pub fn models(allocator: std.mem.Allocator, option: Value) ![]const Model {
    var result: std.ArrayList(Model) = .empty;
    var known: std.StringHashMapUnmanaged(void) = .empty;
    for (items(field(option, "options"))) |entry| {
        const grouped = field(entry, "options");
        for (if (grouped == .array) grouped.array.items else &[_]Value{entry}) |candidate| {
            const id = text(field(candidate, "value"));
            if (!validModel(id) or (try known.getOrPut(allocator, id)).found_existing) continue;
            if (result.items.len >= 512) return error.CatalogTooLarge;
            try result.append(allocator, .{ .id = id, .name = text(field(candidate, "name")) });
        }
    }
    if (result.items.len == 0) return error.ModelSelectorUnavailable;
    return result.items;
}

pub fn validModel(id: []const u8) bool {
    if (id.len == 0 or id.len > 256 or std.ascii.isWhitespace(id[0]) or std.ascii.isWhitespace(id[id.len - 1])) return false;
    for (id) |byte| if (byte < 0x20 or byte == 0x7f) return false;
    var segments = std.mem.splitScalar(u8, id, '/');
    while (segments.next()) |segment| {
        if (segment.len == 0 or eql(u8, segment, ".") or eql(u8, segment, "..")) return false;
    }
    return true;
}

test "location restrictions, quota limits and invalid arguments have distinct statuses" {
    try std.testing.expectEqual(@as(?anyerror, error.UnsupportedLocation), failure("FAILED_PRECONDITION (code 400): User location is not supported for the API use."));
    try std.testing.expectEqual(@as(?anyerror, error.UnsupportedLocation), failure("Your location is not eligible for this service at this time."));
    try std.testing.expectEqual(@as(?anyerror, error.InvalidArgument), failure("INVALID_ARGUMENT"));
    try std.testing.expectEqual(@as(?anyerror, error.QuotaExhausted), failure("Individual quota reached. Please upgrade your subscription."));
    try std.testing.expectEqual(@as(?anyerror, null), failure("FAILED_PRECONDITION"));
}

test "a structured location refusal takes precedence over the generic RPC status" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const allocator = arena.allocator();
    const value = try parse(allocator,
        \\{"message":"INVALID_ARGUMENT","data":{"error":{"reason":"UNSUPPORTED_LOCATION"}}}
    );
    try std.testing.expectEqual(error.UnsupportedLocation, rpcFailure(value));
}

test "all-protocol proxy fills missing schemes without replacing explicit values" {
    var env = std.process.Environ.Map.init(std.testing.allocator);
    defer env.deinit();
    try env.put("ALL_PROXY", "socks5://localhost:1080");
    try env.put("https_proxy", "http://localhost:8080");
    try applyAllProxy(&env);
    try std.testing.expectEqualStrings("socks5://localhost:1080", env.get("HTTP_PROXY").?);
    try std.testing.expectEqualStrings("http://localhost:8080", env.get("https_proxy").?);
}

test "the runtime keeps network and desktop settings without inheriting credentials or overrides" {
    const allocator = std.testing.allocator;
    var parent = Environment.init(allocator);
    defer parent.deinit();
    try parent.put("HOME", "user-home");
    try parent.put("GEMINI_API_KEY", "test-key");
    try parent.put("GOOGLE_APPLICATION_CREDENTIALS", "test-path");
    try parent.put("GOOGLE_GEMINI_BASE_URL", "https://example.invalid");
    try parent.put("AGY_ADC_AUTH", "true");
    try parent.put("NODE_OPTIONS", "test-override");
    try parent.put("CRABFORGE_SUBSCRIPTION_DIRECTORY", "fixture");
    try parent.put("HTTPS_PROXY", "http://localhost:8080");
    try parent.put("DISPLAY", ":0");
    var child = try childEnvironment(allocator, &parent, "private-home", "private-profile");
    defer child.deinit();
    for ([_][]const u8{ "GEMINI_API_KEY", "GOOGLE_APPLICATION_CREDENTIALS", "GOOGLE_GEMINI_BASE_URL", "NODE_OPTIONS", "CRABFORGE_SUBSCRIPTION_DIRECTORY" }) |key| {
        try std.testing.expect(!child.contains(key));
        try std.testing.expect(parent.contains(key));
    }
    try std.testing.expectEqualStrings("private-home", child.get("HOME").?);
    try std.testing.expectEqualStrings("private-profile", child.get("GEMINI_HOME").?);
    try std.testing.expectEqualStrings("false", child.get("AGY_ADC_AUTH").?);
    try std.testing.expectEqualStrings("http://localhost:8080", child.get("HTTPS_PROXY").?);
    try std.testing.expectEqualStrings(":0", child.get("DISPLAY").?);
}

test "ACP model identifiers preserve qualified IDs" {
    try std.testing.expect(validModel("internal/models/first"));
    try std.testing.expect(!validModel("internal/../first"));
    try std.testing.expect(!validModel("internal//first"));
    try std.testing.expect(!validModel("internal/models/first\n"));
}
