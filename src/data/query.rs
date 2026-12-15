use laravel::time::civil::Date;
use serde_json::{Map, Value};

/// A Stats API v2 filter: `["is", "visit:browser", ["Chrome"]]`, a group of filters
/// (`["or", [..]]`), a negation, or any filter Plausible accepts as raw JSON.
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    /// `[operator, dimension, values]`.
    Condition {
        /// `is`, `is_not`, `contains`, … ([`FilterOperator`](crate::enums::FilterOperator)).
        operator: String,
        /// The dimension (`visit:browser`, `event:props:plan`).
        dimension: String,
        /// The values (strings, or numbers such as city ids).
        values: Vec<Value>,
    },
    /// `[operator, [filters]]`: `and` or `or` of the nested filters.
    Group {
        /// `and` or `or`.
        operator: String,
        /// The nested filters.
        filters: Vec<Filter>,
    },
    /// `["not", filter]`.
    Not(Box<Filter>),
    /// A filter given as JSON, sent as is (`has_done`, behavioural filters, …).
    Raw(Value),
}

impl Filter {
    /// `[operator, dimension, values]`. A single value becomes a one-item list; a JSON list (or
    /// object) gives its items.
    pub fn condition(operator: impl AsRef<str>, dimension: impl AsRef<str>, values: impl FilterValues) -> Self {
        Self::Condition {
            operator: operator.as_ref().to_owned(),
            dimension: dimension.as_ref().to_owned(),
            values: values.into_values(),
        }
    }

    /// `["or", [filters]]`.
    pub fn or(filters: impl IntoIterator<Item = Filter>) -> Self {
        Self::Group {
            operator: "or".to_owned(),
            filters: filters.into_iter().collect(),
        }
    }

    /// `["and", [filters]]`.
    pub fn and(filters: impl IntoIterator<Item = Filter>) -> Self {
        Self::Group {
            operator: "and".to_owned(),
            filters: filters.into_iter().collect(),
        }
    }

    /// `["not", filter]`.
    #[allow(clippy::should_implement_trait)] // a constructor, not negation of a value
    pub fn not(filter: Filter) -> Self {
        Self::Not(Box::new(filter))
    }

    /// The filter as Plausible reads it.
    pub fn to_json(&self) -> Value {
        match self {
            Self::Condition {
                operator,
                dimension,
                values,
            } => Value::Array(vec![
                Value::String(operator.clone()),
                Value::String(dimension.clone()),
                Value::Array(values.clone()),
            ]),
            Self::Group { operator, filters } => Value::Array(vec![
                Value::String(operator.clone()),
                Value::Array(filters.iter().map(Self::to_json).collect()),
            ]),
            Self::Not(filter) => Value::Array(vec![Value::String("not".to_owned()), filter.to_json()]),
            Self::Raw(value) => value.clone(),
        }
    }

    /// `orWhere`: `filter` joined to this one under `or`, extending this filter when it already
    /// is an `or` group.
    pub(crate) fn or_with(self, filter: Filter) -> Self {
        match self {
            Self::Group { operator, mut filters } if operator == "or" => {
                filters.push(filter);
                Self::Group { operator, filters }
            }
            Self::Raw(Value::Array(mut items))
                if items.first().and_then(Value::as_str) == Some("or") && items.get(1).is_some_and(Value::is_array) =>
            {
                if let Some(Value::Array(group)) = items.get_mut(1) {
                    group.push(filter.to_json());
                }
                Self::Raw(Value::Array(items))
            }
            last => Self::or([last, filter]),
        }
    }
}

impl From<Value> for Filter {
    fn from(value: Value) -> Self {
        Self::Raw(value)
    }
}

/// The values of a filter condition: one value or a list.
pub trait FilterValues {
    /// The values as JSON.
    fn into_values(self) -> Vec<Value>;
}

macro_rules! single_values {
    ($($type:ty),*) => {$(
        impl FilterValues for $type {
            fn into_values(self) -> Vec<Value> {
                vec![Value::from(self)]
            }
        }
    )*};
}

single_values!(&str, String, i32, i64, u32, u64, bool);

/// PHP's `is_array($v) ? array_values($v) : [$v]`: a list is its items, an object its values in
/// order, anything else a one-item list.
impl FilterValues for Value {
    fn into_values(self) -> Vec<Value> {
        match self {
            Value::Array(items) => items,
            Value::Object(map) => map.into_iter().map(|(_, value)| value).collect(),
            other => vec![other],
        }
    }
}

impl<T: Into<Value>> FilterValues for Vec<T> {
    fn into_values(self) -> Vec<Value> {
        self.into_iter().map(Into::into).collect()
    }
}

impl<T: Into<Value>, const N: usize> FilterValues for [T; N] {
    fn into_values(self) -> Vec<Value> {
        self.into_iter().map(Into::into).collect()
    }
}

impl<T: Into<Value> + Clone> FilterValues for &[T] {
    fn into_values(self) -> Vec<Value> {
        self.iter().cloned().map(Into::into).collect()
    }
}

/// A sort of a v2 query: `[field, "asc"|"desc"]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderBy {
    /// The metric or dimension.
    pub field: String,
    /// `asc` or `desc`.
    pub direction: String,
}

impl OrderBy {
    /// Ascending by `field`.
    pub fn asc(field: impl AsRef<str>) -> Self {
        Self {
            field: field.as_ref().to_owned(),
            direction: "asc".to_owned(),
        }
    }

    /// Descending by `field`.
    pub fn desc(field: impl AsRef<str>) -> Self {
        Self {
            field: field.as_ref().to_owned(),
            direction: "desc".to_owned(),
        }
    }

    /// The sort as Plausible reads it.
    pub fn to_json(&self) -> Value {
        Value::Array(vec![
            Value::String(self.field.clone()),
            Value::String(self.direction.clone()),
        ])
    }
}

/// The `include` options of a v2 query, in the order you set them (`imports`, `time_labels`,
/// `total_rows`, `comparisons`, or any option Plausible adds).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Include {
    options: Map<String, Value>,
}

impl Include {
    /// No options.
    pub fn new() -> Self {
        Self::default()
    }

    /// Include imported data.
    #[must_use]
    pub fn imports(self, on: bool) -> Self {
        self.option("imports", on)
    }

    /// Include time labels.
    #[must_use]
    pub fn time_labels(self, on: bool) -> Self {
        self.option("time_labels", on)
    }

    /// Include the total row count.
    #[must_use]
    pub fn total_rows(self, on: bool) -> Self {
        self.option("total_rows", on)
    }

    /// Compare with another period (`{"mode": "previous_period"}`).
    #[must_use]
    pub fn comparisons(self, comparisons: Value) -> Self {
        self.option("comparisons", comparisons)
    }

    /// Any option.
    #[must_use]
    pub fn option(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.options.insert(name.into(), value.into());
        self
    }

    /// Whether no option is set.
    pub fn is_empty(&self) -> bool {
        self.options.is_empty()
    }

    /// The options as Plausible reads them.
    pub fn to_json(&self) -> Value {
        Value::Object(self.options.clone())
    }

    // PHP's `[]`: an empty include is a JSON list in the cache key.
    pub(crate) fn to_php_json(&self) -> Value {
        if self.options.is_empty() {
            Value::Array(Vec::new())
        } else {
            self.to_json()
        }
    }
}

/// The `date_range` of a v2 query: a period (`"30d"`, `"all"`) or two dates (or ISO 8601
/// date-times).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateRange {
    /// A period such as `7d`.
    Period(String),
    /// `[start, end]`.
    Between(String, String),
}

impl DateRange {
    /// `[start, end]` of two dates.
    pub fn dates(start: Date, end: Date) -> Self {
        Self::Between(start.to_string(), end.to_string())
    }

    /// The range as Plausible reads it.
    pub fn to_json(&self) -> Value {
        match self {
            Self::Period(period) => Value::String(period.clone()),
            Self::Between(start, end) => Value::Array(vec![Value::String(start.clone()), Value::String(end.clone())]),
        }
    }
}

impl From<&str> for DateRange {
    fn from(period: &str) -> Self {
        Self::Period(period.to_owned())
    }
}

impl From<String> for DateRange {
    fn from(period: String) -> Self {
        Self::Period(period)
    }
}

impl From<crate::enums::Period> for DateRange {
    fn from(period: crate::enums::Period) -> Self {
        Self::Period(period.as_str().to_owned())
    }
}

impl From<(Date, Date)> for DateRange {
    fn from((start, end): (Date, Date)) -> Self {
        Self::dates(start, end)
    }
}
