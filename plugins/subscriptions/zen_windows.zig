const std = @import("std");
const p = @import("protocol.zig");
const windows = std.os.windows;
const wide = std.unicode.utf8ToUtf16LeStringLiteral;
const Handle = *anyopaque;
const String = windows.LPCWSTR;
const Bool = windows.BOOL;

extern "winhttp" fn WinHttpOpen(agent: String, access: u32, proxy: ?String, bypass: ?String, flags: u32) callconv(.winapi) ?Handle;
extern "winhttp" fn WinHttpSetTimeouts(session: Handle, resolve: i32, connect: i32, send: i32, receive: i32) callconv(.winapi) Bool;
extern "winhttp" fn WinHttpConnect(session: Handle, host: String, port: u16, reserved: u32) callconv(.winapi) ?Handle;
extern "winhttp" fn WinHttpOpenRequest(connection: Handle, method: String, path: String, version: ?String, referrer: ?String, types: ?[*]const ?String, flags: u32) callconv(.winapi) ?Handle;
extern "winhttp" fn WinHttpSetOption(request: Handle, option: u32, value: *const u32, size: u32) callconv(.winapi) Bool;
extern "winhttp" fn WinHttpSendRequest(request: Handle, headers: ?String, length: u32, data: ?*anyopaque, size: u32, total: u32, context: usize) callconv(.winapi) Bool;
extern "winhttp" fn WinHttpReceiveResponse(request: Handle, reserved: ?*anyopaque) callconv(.winapi) Bool;
extern "winhttp" fn WinHttpQueryHeaders(request: Handle, info: u32, name: ?String, value: *u32, size: *u32, index: ?*u32) callconv(.winapi) Bool;
extern "winhttp" fn WinHttpReadData(request: Handle, data: [*]u8, length: u32, read: *u32) callconv(.winapi) Bool;
extern "winhttp" fn WinHttpCloseHandle(handle: Handle) callconv(.winapi) Bool;

const automatic_proxy = 4;
const secure = 0x00800000;
const option_redirect_policy = 88;
const option_auto_logon_policy = 77;
const redirect_never: u32 = 0;
const auto_logon_never: u32 = 2;
const numeric_status = 19 | 0x20000000;

// Keep this request anonymous and let Windows apply its per-destination proxy rules.
pub fn catalog(a: p.Allocator) !p.Value {
    const session = WinHttpOpen(wide("Crabforge/1"), automatic_proxy, null, null, 0) orelse return error.UpstreamUnavailable;
    defer _ = WinHttpCloseHandle(session);
    if (!WinHttpSetTimeouts(session, 3500, 4500, 4000, 7500).toBool()) return error.UpstreamUnavailable;
    const connection = WinHttpConnect(session, wide("opencode.ai"), 443, 0) orelse return error.UpstreamUnavailable;
    defer _ = WinHttpCloseHandle(connection);
    const request = WinHttpOpenRequest(connection, wide("GET"), wide("/inference/v1/models"), null, null, null, secure) orelse return error.UpstreamUnavailable;
    defer _ = WinHttpCloseHandle(request);
    if (!WinHttpSetOption(request, option_redirect_policy, &redirect_never, @sizeOf(u32)).toBool() or
        !WinHttpSetOption(request, option_auto_logon_policy, &auto_logon_never, @sizeOf(u32)).toBool()) return error.UpstreamUnavailable;
    if (!WinHttpSendRequest(request, null, 0, null, 0, 0, 0).toBool() or !WinHttpReceiveResponse(request, null).toBool()) return error.UpstreamUnavailable;
    var status: u32 = 0;
    var length: u32 = @sizeOf(u32);
    if (!WinHttpQueryHeaders(request, numeric_status, null, &status, &length, null).toBool()) return error.InvalidResponse;
    if (status != 200) return p.failure(status);
    // The parsed catalog borrows strings from this account operation's arena.
    var body: std.ArrayList(u8) = .empty;
    var buffer: [16 * 1024]u8 = undefined;
    while (true) {
        var read: u32 = 0;
        if (!WinHttpReadData(request, &buffer, buffer.len, &read).toBool()) return error.InvalidResponse;
        if (read == 0) break;
        if (body.items.len + read > 4 * 1024 * 1024) return error.InvalidResponse;
        try body.appendSlice(a, buffer[0..read]);
    }
    const result = try p.parse(a, body.items);
    if (result != .object or p.get(result, "error") != .null) return error.InvalidResponse;
    return result;
}
