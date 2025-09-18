#[cfg(feature = "grammar")]
use crate::grammar::RuleDef;

#[cfg(feature = "grammar")]
use crate::grammar::IndexMap;

pub trait Rule {
    /// Returns the [RuleDef] for this [Rule] as represented by tree-sitter.
    #[cfg(feature = "grammar")]
    fn get_rule_definition() -> RuleDef;

    /// Returns the rule name for this [Rule] if it is a named rule.
    #[cfg(feature = "grammar")]
    fn get_rule_name() -> Option<&'static str> {
        None
    }

    #[cfg(feature = "grammar")]
    /// Traverse the [NamedRule] rules of this [Rule], recursively adding their rule definitions to `result`.
    fn discover_named_child_rule_definitions(
        result: IndexMap<&'static str, RuleDef>,
    ) -> IndexMap<&'static str, RuleDef>;

    // /// Extracts directly from a node.
    // fn extract_node(n: Node<'tree>, source: &'tree [u8]) -> NodeParseResult<'tree, Self>
    // where
    //     Self: Sized,
    // {
    //     let mut ctx = ExtractContext {
    //         last_pt: n.start_position(),
    //         last_idx: n.start_byte(),
    //         field_name: "",
    //         rule_name: <Self as Rule>::RULE_NAME,
    //     };
    //     // Extract the errors, and try to parse anyway.
    //     let mut errors = vec![];
    //     if n.has_error() {
    //         crate::error::collect_node_errors(n, |e| errors.push(e));
    //     }
    //     // let result = Self::extract(&mut ctx, Some(n), source, ());
    //     let result = Err(ExtractError::empty());
    //     NodeParseResult { result, errors }
    // }
}

pub trait NamedRule: Rule {
    /// The name of this [NamedRule] in the tree-sitter grammar.
    const RULE_NAME: &'static str;

    fn get_rule_name() -> Option<&'static str> {
        Some(Self::RULE_NAME)
    }

    #[cfg(feature = "grammar")]
    /// Adds the current [NamedRule] to `result` if it has not been already added, 
    /// and traverses the [NamedRule] rules of this [Rule], recursively adding their rule definitions to `result`.
    fn get_rule_definitions(
        mut result: IndexMap<&'static str, RuleDef>,
    ) -> IndexMap<&'static str, RuleDef> {
        let definition: RuleDef = <Self as Rule>::get_rule_definition();
        if let None = result.insert(Self::RULE_NAME, definition.clone()) {
            Self::discover_named_child_rule_definitions(result)
        } else {
            result
        }
    }
}

pub trait NestedRule: Rule {
    type InnerRule: Rule;
    /// Creates the rule definition based on the nested rule
    #[cfg(feature = "grammar")]
    fn make_rule_definition(inner: RuleDef) -> RuleDef;
}

impl<T: Rule, Nested: NestedRule<InnerRule = T>> Rule for Nested {
    #[cfg(feature = "grammar")]
    fn get_rule_definition() -> RuleDef {
        let content = match <Self as NestedRule>::InnerRule::get_rule_name() {
            None => <Self as NestedRule>::InnerRule::get_rule_definition(),
            Some(rule_name) => RuleDef::SYMBOL { name: rule_name },
        };
        Self::make_rule_definition(content)
    }

    #[cfg(feature = "grammar")]
    fn discover_named_child_rule_definitions(
        mut result: IndexMap<&'static str, RuleDef>,
    ) -> IndexMap<&'static str, RuleDef> {
        if let Some(rule_name) = <Self as NestedRule>::InnerRule::get_rule_name() {
            // Prevent infinite recursion
            if !result.contains_key(rule_name) {
                result.insert(
                    rule_name,
                    <Self as NestedRule>::InnerRule::get_rule_definition(),
                );
                <Self as NestedRule>::InnerRule::discover_named_child_rule_definitions(result)
            } else {
                result
            }
        } else {
            <Self as NestedRule>::InnerRule::discover_named_child_rule_definitions(result)
        }
    }
}

impl<T: Rule> NestedRule for Vec<T> {
    type InnerRule = T;
    fn make_rule_definition(inner: RuleDef) -> RuleDef {
        RuleDef::REPEAT {
            content: Box::new(inner),
        }
    }
}

impl<T: Rule> NestedRule for Option<T> {
    type InnerRule = T;
    fn make_rule_definition(inner: RuleDef) -> RuleDef {
        RuleDef::CHOICE {
            members: vec![RuleDef::BLANK, inner],
        }
    }
}

macro_rules! rule_for_tuple {
    ($($t:ident),*) => {
       impl<$($t: Rule),*> Rule for ($($t),*)
       {
            /// Returns the [RuleDef] for this [Rule] as represented by tree-sitter.
            #[cfg(feature = "grammar")]
            fn get_rule_definition() -> RuleDef {
                let members = vec![$(
                       match <$t as crate::rule::Rule>::get_rule_name() {
                            Some(rule_name) => RuleDef::SYMBOL { name: rule_name },
                            None => <$t as crate::rule::Rule>::get_rule_definition()
                       },
                  )*
                ];
                RuleDef::SEQ {
                    members,
                }
            }

            #[allow(unused_mut)]
            #[cfg(feature = "grammar")]
            /// Traverse the [NamedRule] rules of this [Rule], recursively adding their rule definitions to `result`.
            fn discover_named_child_rule_definitions(
                mut result: IndexMap<&'static str, RuleDef>,
            ) -> IndexMap<&'static str, RuleDef> {
                $(
                    let mut result = if let Some(rule_name) = <$t as crate::rule::Rule>::get_rule_name() {
                           if !result.contains_key(rule_name) {
                                result.insert(
                                    rule_name,
                                    <$t as crate::rule::Rule>::get_rule_definition(),
                                );
                                <$t as crate::rule::Rule>::discover_named_child_rule_definitions(result)
                            } else {
                                result
                            }
                    } else {
                        <$t as crate::rule::Rule>::discover_named_child_rule_definitions(result)
                    };
                )*
                result
            }
        }
    };
}

rule_for_tuple!(T1, T2);
rule_for_tuple!(T1, T2, T3);
rule_for_tuple!(T1, T2, T3, T4);
rule_for_tuple!(T1, T2, T3, T4, T5);
rule_for_tuple!(T1, T2, T3, T4, T5, T6);
rule_for_tuple!(T1, T2, T3, T4, T5, T6, T7);
rule_for_tuple!(T1, T2, T3, T4, T5, T6, T7, T8);
