# Named child property rows

## Decisions

Resolve the declared child type through the same member lookup used for concrete nodes. Include keys from the effective
defaults for this parent and child so a reader can still inspect, override, or clear a conditional value. The
configuration continues to accept typed conditional defaults.

## Risks

Clearing the last conditional value can remove the selected row. Cover that transition and the case where clearing a
local override reveals an inherited value.
