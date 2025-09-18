use crate::grammar::RuleDef;
use crate::rule::{NestedRule, Rule};
use std::fmt::{Debug, Display, Formatter};

/// A vector containing at least one element
pub struct Vec1<T> {
    inner: Vec<T>,
}

impl<T> Vec1<T> {
    pub fn new(item: T) -> Vec1<T> {
        Vec1 { inner: vec![item] }
    }

    pub fn from_items(head: T, mut rest: Vec<T>) -> Vec1<T> {
        let mut vec = vec![head];
        vec.append(&mut rest);
        Vec1 { inner: rest }
    }
    

    pub fn append_vec(&mut self, rest: &mut Vec<T>) {
        self.inner.append(rest)
    }

    pub fn append_vec1(&mut self, mut rest: Vec1<T>) {
        self.inner.append(&mut rest.inner)
    }

    pub fn iter(&self) -> impl Iterator {
        self.inner.iter()
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.inner.iter_mut()
    }
}

pub enum Vec1Err {
    EmptyVec,
}

impl Debug for Vec1Err {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Vec1Err::EmptyVec => f.write_str("Vec1 must contain 1 or more items"),
        }
    }
}

impl Display for Vec1Err {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Vec1Err::EmptyVec => f.write_str("Vec1 must contain 1 or more items"),
        }
    }
}

impl std::error::Error for Vec1Err {}

impl<T> TryFrom<Vec<T>> for Vec1<T> {
    type Error = Vec1Err;
    fn try_from(value: Vec<T>) -> Result<Self, Self::Error> {
        if value.is_empty() {
            Err(Vec1Err::EmptyVec)
        } else {
            Ok(Vec1 { inner: value })
        }
    }
}

impl<T> From<Vec1<T>> for Vec<T> {
    fn from(value: Vec1<T>) -> Self {
        value.inner
    }
}

impl<T> IntoIterator for Vec1<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<T: Rule> NestedRule for Vec1<T> {
    type InnerRule = T;

    #[cfg(feature = "grammar")]
    fn make_rule_definition(inner: RuleDef) -> RuleDef {
        RuleDef::REPEAT1 {
            content: Box::new(inner),
        }
    }
}
