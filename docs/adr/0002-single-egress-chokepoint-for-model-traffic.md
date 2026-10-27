# All model traffic goes through one outbound port

## Context

- In v0, all models run on the user's machine.
- The product promises that nothing leaves the machine in a form a third party can read.
- Later, we may send small sub-tasks to an external model (Delegated Capability). The rule for what may leave is not decided.
- In v0 there is one model adapter. More adapters will come.

## Decision

Each call to a model goes through one outbound port. This includes calls to the local model.

## Why

- With one port, we can check which data leaves the machine. We do not have to read all the code to know.
- The claim "nothing leaves your machine" becomes a property we can test.
- A future rule for Delegated Capability needs one place to be enforced. This port is that place.
- In v0 only one adapter is behind the port, so the cost is small. If we add the port later, after many adapters exist, the work is much larger.

## Amendment: Connector calls use the same port (ADR 0020)

ADR 0020 widens this decision from model traffic to every call that leaves the machine. Connector calls go through the
same port. The port also refuses a Connector call without an Approval, and writes a Disclosure for each call that
leaves.
