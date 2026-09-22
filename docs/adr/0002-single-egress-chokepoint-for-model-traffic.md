# All model traffic passes through a single egress chokepoint

PER-9 requires the architecture to leave a seam for Delegated Capability while the boundary rule itself stays out of scope. We make that seam an enforceable chokepoint rather than merely an interface: every call to a model, the local one included, passes through one outbound port, so "which bytes left this machine" is answerable by construction instead of by code review.

In v0 the only adapter behind it is local Ollama, so the cost is near zero, while retrofitting a chokepoint after adapters have multiplied is the version that never happens. It gives the future boundary rule exactly one place to be enforced, and it is what upgrades "nothing leaves your machine" from a belief about the current code into a checkable property.
