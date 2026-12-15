; Written for tree-sitter-kotlin-ng, the crate ships no queries.

(line_comment) @comment
(block_comment) @comment
(shebang) @comment

(string_literal) @string
(multiline_string_literal) @string
(character_literal) @string
(escape_sequence) @escape
(interpolation) @embedded
(number_literal) @number
(float_literal) @number

(annotation) @attribute
(label) @label

(class_declaration name: (_) @type)
(object_declaration name: (_) @type)
(type_alias (identifier) @type)
(user_type (identifier) @type)

(function_declaration name: (_) @function)
(call_expression (identifier) @function)
(call_expression (navigation_expression (identifier) @function.method))

(parameter (identifier) @variable.parameter)
(navigation_expression (identifier) @property)

(this_expression) @variable.builtin
(super_expression) @variable.builtin

[
  "abstract" "actual" "as" "by" "catch" "class" "companion" "const" "constructor"
  "crossinline" "data" "do" "else" "enum" "expect" "external" "final" "finally"
  "for" "fun" "get" "if" "import" "in" "infix" "init" "inline" "inner" "interface"
  "internal" "is" "lateinit" "noinline" "object" "open" "operator" "out" "override"
  "package" "private" "protected" "public" "return" "sealed" "set" "suspend"
  "tailrec" "throw" "try" "typealias" "val" "value" "var" "vararg" "when" "where"
  "while"
] @keyword

["!!" "?:" "->"] @operator
