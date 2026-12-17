# Windows unsafe code review

This review covers specific Windows API boundaries in the standalone and Store builds. It does not certify all unsafe blocks.

| Area | Finding | Change |
| --- | --- | --- |
| Preview capture in `snapshot.rs` | The code could read DIB memory after a failed selection, copy or flush. | Check dimensions, device contexts, bitmap selection, copy and flush before reading. Release owned handles on failure. |
| Drag images in `ghost.rs` | Signed dimension multiplication could overflow and the raw copy assumed a valid destination. | Validate the BGRA buffer and destination before copying the exact byte count. |
| Icons in `apps.rs` and `gfx.rs` | Partial GDI reads could enter the image pipeline. | Reject incomplete rows and missing device contexts. Retain stride and length checks for Direct2D. |
| Display placement in `dock.rs` and `liquid.rs` | A second failed monitor query during disconnect could leave zero or stale bounds. | Stop the failed placement, release its reservation, check window position and capture geometry, and use 96 DPI if scaling is unavailable. |
| HDR enumeration in `tiles.rs` | A topology change between sizing and enumeration could temporarily hide HDR controls. | Retry up to three times when Windows reports insufficient buffer space. Skip empty topology. |
| Explorer reservations in `taskbar.rs` | A failed move or invalid shell rectangle could leave cached work-area state. | Validate monitor-relative bounds, including negative coordinates. Release failed reservations and cache only successful placements. |

## Verification and remaining work

The automated suites cover buffer sizing, preview defaults, cache limits, negative screen coordinates and HDR state selection. The hidden dock test exercises actual Windows composition and both side orientations. The HDR grid test simulates capability changes without changing display settings.

Before a public rollout, exercise physical unplug/reconnect with mixed DPI, real HDR switching, Explorer restart, failed graphics allocation and work-area restoration. The interactive `repeated_reservations_reach_explorer` test changes the live desktop work area, so run it on an isolated desktop. Check that taskbar visibility and the original work area return after exit.
