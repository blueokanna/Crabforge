const std = @import("std");

pub fn main(init: std.process.Init) !void {
    try @import("main.zig").run(init, .opencode_zen_free);
}
