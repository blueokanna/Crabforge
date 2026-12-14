const std = @import("std");
const p = @import("protocol.zig");
const get = p.get;
const Value = p.Value;

pub const method = "_kiro/account/getUsage";

pub fn advertised(caps: Value) bool {
    const kiro = get(get(get(caps, "agentCapabilities"), "_meta"), "kiro");
    for (p.items(get(kiro, "extensionMethods"))) |name| if (p.eq(p.text(name), method)) return true;
    return false;
}

pub const Quota = struct {
    id: []const u8,
    remaining_percent: f64,
    limit: f64,
    unit: []const u8,
    reset_at: ?i64,
};

fn number(value: Value) ?f64 {
    const n: f64 = switch (value) {
        .float => value.float,
        .integer => @floatFromInt(value.integer),
        else => return null,
    };
    return if (std.math.isFinite(n) and n >= 0) n else null;
}

fn resetAt(value: Value) ?i64 {
    const n = number(value) orelse return null;
    if (n >= 1e9 and n < 1e10) return @intFromFloat(n);
    if (n >= 1e12 and n < 1e13) return @intFromFloat(n / 1000);
    return null;
}

pub fn quotas(a: p.Allocator, report: Value) ![]const Quota {
    // ACP context usage describes the prompt window. Only account credits can limit routing.
    var found: ?Quota = null;
    for (p.items(get(report, "usageBreakdownList"))) |item| {
        if (!p.eq(p.text(get(item, "resourceType")), "CREDIT")) continue;
        const limit = number(get(item, if (item.object.contains("usageLimitWithPrecision")) "usageLimitWithPrecision" else "usageLimit")) orelse return &.{};
        const used = number(get(item, if (item.object.contains("currentUsageWithPrecision")) "currentUsageWithPrecision" else "currentUsage")) orelse return &.{};
        const bonuses = get(item, "bonuses");
        const trial = get(item, "freeTrialInfo");
        if (limit <= 0 or found != null) return &.{};
        if (bonuses != .null and (bonuses != .array or bonuses.array.items.len != 0)) return &.{};
        if (trial != .null and !p.eq(p.text(get(trial, "freeTrialStatus")), "EXPIRED")) return &.{};
        found = .{
            .id = "credits",
            .unit = "credits",
            .limit = limit,
            .remaining_percent = (1 - @min(1, used / limit)) * 100,
            .reset_at = resetAt(get(item, "nextDateReset")) orelse resetAt(get(report, "nextDateReset")),
        };
    }
    const quota = found orelse return &.{};
    return a.dupe(Quota, &.{quota});
}
