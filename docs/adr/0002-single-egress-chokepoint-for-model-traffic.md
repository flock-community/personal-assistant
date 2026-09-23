# All model traffic passes through a single egress chokepoint

## Decision

Each call to a model goes through one outbound port. This includes calls to the local model.

## Why

- With one port, we can check which data leaves the machine. We do not have to read all the code to know.
- The claim "nothing leaves your machine" becomes a property we can test.
- A future rule for Delegated Capability needs one place to be enforced. This port is that place.
- In v0 only one adapter is behind the port, so the cost is small. If we add the port later, after many adapters exist, the work is much larger.
