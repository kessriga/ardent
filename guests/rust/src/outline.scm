; Outline query of the Rust format plugin (spec rust-format).
;
; Each item, field and enum variant has its own node. The Rust guest attaches its leading annotations.
; Labels are the keyword and the name. A negative impl leaves out its `!`, because the engine joins label captures with
; spaces.

; Items

(
  (mod_item "mod" @label name: (_) @label) @node
  (#set! kind "mod"))

(
  (impl_item "impl" @label trait: (_)? @label "for"? @label type: (_) @label) @node
  (#set! kind "impl"))

(
  (trait_item "trait" @label name: (_) @label) @node
  (#set! kind "trait"))

(
  (function_item "fn" @label name: (_) @label) @node
  (#set! kind "fn"))

(
  (function_signature_item "fn" @label name: (_) @label) @node
  (#set! kind "fn"))

(
  (struct_item "struct" @label name: (_) @label) @node
  (#set! kind "struct"))

(
  (enum_item "enum" @label name: (_) @label) @node
  (#set! kind "enum"))

(
  (union_item "union" @label name: (_) @label) @node
  (#set! kind "union"))

(
  (const_item "const" @label name: (_) @label) @node
  (#set! kind "const"))

(
  (static_item "static" @label name: (_) @label) @node
  (#set! kind "static"))

(
  (type_item "type" @label name: (_) @label) @node
  (#set! kind "type"))

(
  (associated_type "type" @label name: (_) @label) @node
  (#set! kind "type"))

(
  (macro_definition "macro_rules!" @label name: (_) @label) @node
  (#set! kind "macro"))

(
  (foreign_mod_item (extern_modifier) @label) @node
  (#set! kind "extern"))

; Fields and enum variants

(
  (field_declaration name: (_) @label) @node
  (#set! kind "field"))

(
  (enum_variant name: (_) @label) @node
  (#set! kind "variant"))

; A tuple field is a bare type in an ordered field list.
(ordered_field_declaration_list
  type: (_) @node
  (#set! kind "field"))

; Named function parts contain their declarations and nested items.
((_ "fn" name: (_) type_parameters: (type_parameters) @node)
  (#set! kind "generic-params"))

((_ "fn" name: (_) parameters: (parameters) @node)
  (#set! kind "params"))

((_ "fn" name: (_) (where_clause) @node)
  (#set! kind "where"))

((_ "fn" name: (_) (where_clause (where_predicate) @node @label))
  (#set! kind "where-predicate"))

((function_item body: (block) @node)
  (#set! kind "body"))

; A named function owns its signature. Function-pointer types and closures can also have parameter lists.
((_ "fn" name: (_) type_parameters: (type_parameters
  [
    (type_parameter name: (_) @label)
    (const_parameter name: (_) @label)
    (lifetime_parameter name: (_) @label)
    (metavariable) @label
  ] @node))
  (#set! kind "generic"))

((_ "fn" name: (_) parameters: (parameters
  [
    (parameter pattern: _ @label)
    (self_parameter (self) @label)
    (variadic_parameter pattern: _ @label)
    (variadic_parameter !pattern "..." @label)
    (_type)
    "_"
  ] @node))
  (#set! kind "parameter"))

; Inner annotations belong to the enclosing scope.
((inner_attribute_item) @node (#set! kind "attribute"))
([(line_comment inner: (inner_doc_comment_marker))
  (block_comment inner: (inner_doc_comment_marker))] @node (#set! kind "doc-comment"))
