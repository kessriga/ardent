# rust-format delta

## MODIFIED Requirements

### Requirement: Expose Rust documentation text as node content

The Rust component SHALL supply a documentation comment’s text as `system.node.content`. A written function body SHALL
supply the code between its braces on its own `system.node.content` property. A bodyless signature SHALL supply no body
text. The Rust component SHALL expose types such as `rust.fn` and `rust.file` as structural types and `rust.vis-item` as
a mixin.

#### Scenario: Read a documented function

- **WHEN** a function starts with `/// Reads the gauge.`
- **THEN** its documentation comment shows `Reads the gauge.` as content and the function shows its whole Source passage

#### Scenario: Read a function body

- **WHEN** the reader inspects the body of `fn double(n: u64) -> u64 { n * 2 }`
- **THEN** its `content` is `n * 2`

#### Scenario: Read a parameter declaration

- **WHEN** the reader opens the properties of `crests` in `fn observe(&self, mut crests: [Centimetres; 3])`
- **THEN** the content row shows `mut crests: [Centimetres; 3]` and the receiver’s content is `&self`
