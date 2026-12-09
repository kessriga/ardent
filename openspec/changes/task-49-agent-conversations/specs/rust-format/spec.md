# rust-format delta

## MODIFIED Requirements

### Requirement: Expose Rust documentation text as node content

The Rust component SHALL supply a documentation comment’s text as `system.node.content`. A written function body SHALL
supply the code between its braces on its own `system.node.content` property. A bodyless signature SHALL supply no body
text. The Rust component SHALL expose types such as `rust.fn` and `rust.file` as structural types and `rust.vis-item` as
a mixin.

#### Scenario: Read a documented function

- **WHEN** a function starts with `/// Reads the gauge.`
- **THEN** its documentation comment supplies `Reads the gauge.` as `system.node.content` and the function leaves its
  own `system.node.content` unset

#### Scenario: Read a function body

- **WHEN** the reader inspects the body of `fn double(n: u64) -> u64 { n * 2 }`
- **THEN** its `content` is `n * 2`
