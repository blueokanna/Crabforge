const std = @import("std");
const acp = @import("acp.zig");
const field = acp.field;
const text = acp.text;
const Value = std.json.Value;

pub const Quota = struct {
    id: []const u8,
    model: []const u8,
    remaining_percent: ?f64,
    reset_at: ?u64,
};

pub fn quotas(allocator: std.mem.Allocator, report: Value, models: []const acp.Model) ![]const Quota {
    const command = field(report, "command");
    const data = if (command == .null) report else if (acp.is(field(report, "status"), "SUCCESS") and acp.is(field(command, "name"), "usage")) field(command, "data") else return &.{};
    var result: std.ArrayList(Quota) = .empty;
    for (acp.items(field(data, "groups"))) |group| {
        const description = text(field(group, "description"));
        const name = text(either(group, "displayName", "display_name", "name"));
        for (acp.items(field(group, "buckets"))) |bucket| {
            const id = text(either(bucket, "bucketId", "bucket_id", "id"));
            const disabled = field(bucket, "disabled");
            if (id.len == 0 or id.len > 128 or (disabled == .bool and disabled.bool)) continue;
            const remaining = field(bucket, "remaining");
            var fraction = either(bucket, "remainingFraction", "remaining_fraction", "");
            if (fraction == .null) fraction = either(remaining, "remainingFraction", "remaining_fraction", "");
            if (fraction == .null and acp.is(field(remaining, "case"), "remainingFraction")) fraction = field(remaining, "value");
            const amount: f64 = switch (fraction) {
                .integer => @floatFromInt(fraction.integer),
                .float => fraction.float,
                else => -1,
            };
            const reset = resetAt(either(bucket, "resetTime", "reset_time", ""));
            for (models) |model| {
                if (!belongs(model, description, name)) continue;
                if (result.items.len >= 2048) return error.TooManyQuotaWindows;
                try result.append(allocator, .{
                    .id = id,
                    .model = model.id,
                    .remaining_percent = if (amount >= 0 and amount <= 1) amount * 100 else null,
                    .reset_at = reset,
                });
            }
        }
    }
    return result.items;
}

fn either(value: Value, camel: []const u8, snake: []const u8, fallback: []const u8) Value {
    const primary = field(value, camel);
    if (primary != .null) return primary;
    const alternate = field(value, snake);
    return if (alternate != .null or fallback.len == 0) alternate else field(value, fallback);
}

fn belongs(model: acp.Model, description: []const u8, group: []const u8) bool {
    if (model.name.len == 0) return false;
    const trim = std.mem.trim;
    var name = trim(u8, model.name, " \t\r\n");
    for ([_][]const u8{ " (Low)", " (Medium)", " (High)", " (Minimal)", " (XHigh)", " (Max)" }) |suffix| {
        if (std.ascii.endsWithIgnoreCase(name, suffix)) {
            name = name[0 .. name.len - suffix.len];
            break;
        }
    }
    const prefix = "Models within this group:";
    if (std.ascii.findIgnoreCase(description, prefix)) |start| {
        const names = description[start + prefix.len ..];
        var segments = std.mem.splitScalar(u8, names, ',');
        while (segments.next()) |segment| {
            if (std.ascii.eqlIgnoreCase(name, trim(u8, segment, " \t\r\n"))) return true;
            if (std.ascii.findIgnoreCase(segment, " and ")) |separator| {
                if (std.ascii.eqlIgnoreCase(name, trim(u8, segment[0..separator], " \t")) or
                    std.ascii.eqlIgnoreCase(name, trim(u8, segment[separator + 5 ..], " \t\r\n"))) return true;
            }
        }
        return false;
    }
    const suffix = " models";
    const label = if (std.ascii.endsWithIgnoreCase(group, suffix)) group[0 .. group.len - suffix.len] else group;
    return std.ascii.eqlIgnoreCase(name, label);
}

fn resetAt(value: Value) ?u64 {
    if (value == .integer and value.integer > 0) return epochSeconds(@intCast(value.integer));
    const raw = text(value);
    if (std.fmt.parseInt(u64, raw, 10)) |number| return epochSeconds(number) else |_| {}
    if (raw.len < 20 or raw[4] != '-' or raw[7] != '-' or raw[10] != 'T' or raw[13] != ':' or raw[16] != ':') return null;
    const year = std.fmt.parseInt(u16, raw[0..4], 10) catch return null;
    const month = std.fmt.parseInt(u8, raw[5..7], 10) catch return null;
    const day = std.fmt.parseInt(u8, raw[8..10], 10) catch return null;
    const hour = std.fmt.parseInt(u8, raw[11..13], 10) catch return null;
    const minute = std.fmt.parseInt(u8, raw[14..16], 10) catch return null;
    const second = std.fmt.parseInt(u8, raw[17..19], 10) catch return null;
    if (year < 1970 or month < 1 or month > 12 or day < 1 or hour > 23 or minute > 59 or second > 59) return null;
    const epoch = std.time.epoch;
    const calendar_month: epoch.Month = @fromBackingInt(@intCast(month));
    if (day > epoch.getDaysInMonth(year, calendar_month)) return null;
    var days: i64 = day - 1;
    for (1970..year) |y| days += epoch.getDaysInYear(@intCast(y));
    for (1..month) |m| days += epoch.getDaysInMonth(year, @fromBackingInt(@intCast(m)));
    var zone = raw[19..];
    if (zone[0] == '.') {
        var end: usize = 1;
        while (end < zone.len and std.ascii.isDigit(zone[end])) : (end += 1) {}
        if (end == 1) return null;
        zone = zone[end..];
    }
    const offset: i64 = if (std.mem.eql(u8, zone, "Z")) 0 else blk: {
        if (zone.len != 6 or (zone[0] != '+' and zone[0] != '-') or zone[3] != ':') return null;
        const hours = std.fmt.parseInt(u8, zone[1..3], 10) catch return null;
        const minutes = std.fmt.parseInt(u8, zone[4..6], 10) catch return null;
        if (hours > 23 or minutes > 59) return null;
        const seconds = @as(i64, hours) * 3600 + @as(i64, minutes) * 60;
        break :blk if (zone[0] == '+') seconds else -seconds;
    };
    const timestamp = days * 86400 + @as(i64, hour) * 3600 + @as(i64, minute) * 60 + second - offset;
    return if (timestamp > 0) @intCast(timestamp) else null;
}

fn epochSeconds(value: u64) ?u64 {
    const seconds = if (value >= 100_000_000_000) value / 1000 else value;
    return if (seconds > 0 and seconds <= 253_402_300_799) seconds else null;
}

test "quota matches ACP model names and keeps unmapped windows out of routing" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const allocator = arena.allocator();
    const report = try acp.parse(allocator,
        \\{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[
        \\{"name":"Gemini Models","description":"Models within this group: Gemini 4 Hydrogen, Gemini 3.8 Flash",
        \\ "buckets":[{"id":"weekly","remaining_fraction":0.42,"reset_time":"2026-11-22T12:19:33.5+01:00"}]},
        \\{"name":"Other Models","buckets":[{"id":"unknown","remaining_fraction":0}]}
        \\]}}}
    );
    const response = try quotas(allocator, report, &.{ .{ .id = "models/hydrogen-high", .name = "Gemini 4 Hydrogen (High)" }, .{ .id = "argon", .name = "Gemini 4 Argon" } });
    try std.testing.expectEqual(@as(usize, 1), response.len);
    try std.testing.expectEqualStrings("models/hydrogen-high", response[0].model);
    try std.testing.expectEqual(@as(?f64, 42), response[0].remaining_percent);
    try std.testing.expectEqual(resetAt(.{ .string = "2026-11-22T11:19:33Z" }), response[0].reset_at);
    try std.testing.expect(response[0].reset_at != null);
}
