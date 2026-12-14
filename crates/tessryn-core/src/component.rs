//! Typed component descriptors (PRD §18.2, ADR-012).
//!
//! A public widget is declared once with [`component!`](crate::component!). The macro
//! generates the widget's props struct, its constructor and setters, and a
//! [`ComponentDescriptor`] built from the same declaration, so the registry can't drift
//! from the compiled API. Descriptors are static facts about the type: they never
//! contain runtime values, callbacks or private fields.

use tessryn_scene::Color;
use tessryn_semantics::Role;

/// What kind of value a prop holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PropKind {
    /// Text.
    Text,
    /// True or false.
    Bool,
    /// A number, such as a length in logical units.
    Number,
    /// A whole number.
    Integer,
    /// An sRGB colour.
    Color,
}

impl PropKind {
    /// The lowercase name used in the registry.
    pub fn as_str(self) -> &'static str {
        match self {
            PropKind::Text => "text",
            PropKind::Bool => "bool",
            PropKind::Number => "number",
            PropKind::Integer => "integer",
            PropKind::Color => "color",
        }
    }
}

/// A prop's default value, as the registry shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum PropValue {
    /// Text.
    Text(String),
    /// True or false.
    Bool(bool),
    /// A number.
    Number(f64),
    /// A whole number.
    Integer(i64),
    /// A colour as `#rrggbbaa`.
    Color(String),
}

/// A type that can be a component prop.
pub trait Prop {
    /// Its kind.
    const KIND: PropKind;
    /// The value as the registry shows it.
    fn describe(&self) -> PropValue;
}

/// Converts a value into a prop's type, for the constructors, setters and defaults the
/// [`component!`](crate::component!) macro generates.
///
/// A value converts to its own type, and text converts to `String`. Unlike
/// [`Into`], there is only one way to reach each prop type, so a bare literal such as
/// `44.0` or `3` takes the prop's type instead of the compiler guessing one.
pub trait IntoProp<T> {
    /// The value as the prop's type.
    fn into_prop(self) -> T;
}

impl<T: Prop> IntoProp<T> for T {
    fn into_prop(self) -> T {
        self
    }
}

impl IntoProp<String> for &str {
    fn into_prop(self) -> String {
        self.to_owned()
    }
}

impl Prop for String {
    const KIND: PropKind = PropKind::Text;
    fn describe(&self) -> PropValue {
        PropValue::Text(self.clone())
    }
}

impl Prop for bool {
    const KIND: PropKind = PropKind::Bool;
    fn describe(&self) -> PropValue {
        PropValue::Bool(*self)
    }
}

impl Prop for f32 {
    const KIND: PropKind = PropKind::Number;
    fn describe(&self) -> PropValue {
        PropValue::Number(f64::from(*self))
    }
}

impl Prop for u32 {
    const KIND: PropKind = PropKind::Integer;
    fn describe(&self) -> PropValue {
        PropValue::Integer(i64::from(*self))
    }
}

impl Prop for i64 {
    const KIND: PropKind = PropKind::Integer;
    fn describe(&self) -> PropValue {
        PropValue::Integer(*self)
    }
}

impl Prop for Color {
    const KIND: PropKind = PropKind::Color;
    fn describe(&self) -> PropValue {
        PropValue::Color(self.to_string())
    }
}

/// How settled a component's API is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stability {
    /// May change in any release.
    Experimental,
    /// Covered by SemVer.
    Stable,
    /// Will be removed; see its summary for the replacement.
    Deprecated,
}

impl Stability {
    /// The lowercase name used in the registry.
    pub fn as_str(self) -> &'static str {
        match self {
            Stability::Experimental => "experimental",
            Stability::Stable => "stable",
            Stability::Deprecated => "deprecated",
        }
    }
}

/// A target a component supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    /// Android phones.
    Android,
    /// iPhone.
    Ios,
    /// The macOS development host.
    Macos,
}

impl Platform {
    /// The lowercase name used in the registry.
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Android => "android",
            Platform::Ios => "ios",
            Platform::Macos => "macos",
        }
    }
}

/// One prop.
#[derive(Debug, Clone, PartialEq)]
pub struct PropDescriptor {
    /// Field name.
    pub name: &'static str,
    /// Value kind.
    pub kind: PropKind,
    /// Whether the constructor requires it.
    pub required: bool,
    /// The default, for optional props.
    pub default: Option<PropValue>,
    /// From the field's doc comment.
    pub summary: String,
}

/// One event a component emits.
#[derive(Debug, Clone, PartialEq)]
pub struct EventDescriptor {
    /// Field name, such as `on_tap`.
    pub name: &'static str,
    /// The payload type as written, such as `()` or `bool`.
    pub payload: &'static str,
    /// From the field's doc comment.
    pub summary: String,
}

/// Everything tools may know about a component, generated from its declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct ComponentDescriptor {
    /// Stable ID, such as `tessryn.widgets.Button`.
    pub id: &'static str,
    /// The Rust type name.
    pub name: &'static str,
    /// From the type's doc comment.
    pub summary: String,
    /// Its role for assistive technology, if it has one.
    pub role: Option<Role>,
    /// How settled the API is.
    pub stability: Stability,
    /// The SDK version that added it.
    pub since: &'static str,
    /// Targets it supports. A target not listed is unsupported, not unknown.
    pub platforms: Vec<Platform>,
    /// Props, required ones first, in declaration order.
    pub props: Vec<PropDescriptor>,
    /// Events, in declaration order.
    pub events: Vec<EventDescriptor>,
}

/// A component with a generated descriptor.
pub trait Component {
    /// The descriptor generated from the component's declaration.
    fn descriptor() -> ComponentDescriptor;
}

/// Joins doc-comment lines into one paragraph.
#[doc(hidden)]
pub fn doc_text(lines: &[&str]) -> String {
    lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The public components of this SDK build, for the registry. Widgets are added here as
/// they land (B10); a public widget missing from this list fails the registry tests.
pub fn public_components() -> Vec<fn() -> ComponentDescriptor> {
    Vec::new()
}

/// Declares a component: its props struct, constructor, setters and descriptor, all
/// from one declaration.
///
/// ```
/// use tessryn_core::component::{Component, PropKind};
/// use tessryn_core::semantics::Role;
///
/// tessryn_core::component! {
///     /// A tappable button.
///     pub struct Button {
///         id: "tessryn.widgets.Button",
///         role: Some(Role::Button),
///         stability: Experimental,
///         since: "0.1.0",
///         platforms: [Android, Ios, Macos],
///         required: {
///             /// The text shown and announced.
///             label: String,
///         },
///         optional: {
///             /// Whether taps are ignored.
///             disabled: bool = false,
///         },
///         events: {
///             /// Fired when the button is tapped.
///             on_tap: (),
///         },
///     }
/// }
///
/// let b = Button::new("Save").disabled(true).on_tap(|()| {});
/// assert!(b.disabled && b.on_tap.is_some());
/// let d = Button::descriptor();
/// assert_eq!(d.id, "tessryn.widgets.Button");
/// assert_eq!((d.props[0].name, d.props[0].kind, d.props[0].required), ("label", PropKind::Text, true));
/// assert_eq!(d.events[0].payload, "()");
/// ```
#[macro_export]
macro_rules! component {
    (
        $(#[doc = $doc:literal])*
        $vis:vis struct $Name:ident {
            id: $id:literal,
            role: $role:expr,
            stability: $stability:ident,
            since: $since:literal,
            platforms: [$($platform:ident),* $(,)?],
            required: {
                $( $(#[doc = $rdoc:literal])* $req:ident : $rty:ty ),* $(,)?
            },
            optional: {
                $( $(#[doc = $odoc:literal])* $opt:ident : $oty:ty = $odef:expr ),* $(,)?
            },
            events: {
                $( $(#[doc = $edoc:literal])* $event:ident : $payload:ty ),* $(,)?
            } $(,)?
        }
    ) => {
        $(#[doc = $doc])*
        #[derive(Clone)]
        $vis struct $Name {
            $( $(#[doc = $rdoc])* pub $req: $rty, )*
            $( $(#[doc = $odoc])* pub $opt: $oty, )*
            $( $(#[doc = $edoc])* pub $event: ::core::option::Option<::std::rc::Rc<dyn Fn($payload)>>, )*
        }

        impl $Name {
            /// Creates it with its required props; every optional prop takes its default.
            #[allow(clippy::new_without_default)]
            pub fn new($($req: impl $crate::component::IntoProp<$rty>),*) -> Self {
                Self {
                    $( $req: $crate::component::IntoProp::<$rty>::into_prop($req), )*
                    $( $opt: $crate::component::IntoProp::<$oty>::into_prop($odef), )*
                    $( $event: ::core::option::Option::None, )*
                }
            }

            $(
                $(#[doc = $odoc])*
                pub fn $opt(mut self, value: impl $crate::component::IntoProp<$oty>) -> Self {
                    self.$opt = $crate::component::IntoProp::<$oty>::into_prop(value);
                    self
                }
            )*

            $(
                $(#[doc = $edoc])*
                pub fn $event(mut self, handler: impl Fn($payload) + 'static) -> Self {
                    self.$event = ::core::option::Option::Some(::std::rc::Rc::new(handler));
                    self
                }
            )*
        }

        impl $crate::component::Component for $Name {
            fn descriptor() -> $crate::component::ComponentDescriptor {
                use $crate::component::Prop as _;
                $crate::component::ComponentDescriptor {
                    id: $id,
                    name: ::core::stringify!($Name),
                    summary: $crate::component::doc_text(&[$($doc),*]),
                    role: $role,
                    stability: $crate::component::Stability::$stability,
                    since: $since,
                    platforms: ::std::vec![$($crate::component::Platform::$platform),*],
                    props: ::std::vec![
                        $( $crate::component::PropDescriptor {
                            name: ::core::stringify!($req),
                            kind: <$rty as $crate::component::Prop>::KIND,
                            required: true,
                            default: ::core::option::Option::None,
                            summary: $crate::component::doc_text(&[$($rdoc),*]),
                        }, )*
                        $( $crate::component::PropDescriptor {
                            name: ::core::stringify!($opt),
                            kind: <$oty as $crate::component::Prop>::KIND,
                            required: false,
                            default: ::core::option::Option::Some($crate::component::IntoProp::<$oty>::into_prop($odef).describe()),
                            summary: $crate::component::doc_text(&[$($odoc),*]),
                        }, )*
                    ],
                    events: ::std::vec![
                        $( $crate::component::EventDescriptor {
                            name: ::core::stringify!($event),
                            payload: ::core::stringify!($payload),
                            summary: $crate::component::doc_text(&[$($edoc),*]),
                        }, )*
                    ],
                }
            }
        }
    };
}
