//! Serde field helpers shared by the workspace crates.

/// Define a serde-deserialisable struct whose optional fields gain `#[serde(default)]` while its
/// required fields stay required.
///
/// Optional fields are listed in their own block so each field does not repeat its own default
/// attribute. The blocks accept the three grouping delimiters:
///
/// - `required { .. } optional { .. }`
/// - `fields [ .. ] defaults [ .. ]`
/// - `required ( .. ) optional ( .. )`
///
/// Field names, order and types are kept as written; only the optional block receives
/// `#[serde(default)]`.
#[macro_export]
macro_rules! optional_serde_fields {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            required {
                $(
                    $(#[$rmeta:meta])*
                    $rvis:vis $rfield:ident : $rty:ty
                ),* $(,)?
            }
            optional {
                $(
                    $(#[$ometa:meta])*
                    $ovis:vis $ofield:ident : $oty:ty
                ),* $(,)?
            }
        }
    ) => {
        $(#[$meta])*
        $vis struct $name {
            $(
                $(#[$rmeta])*
                $rvis $rfield: $rty,
            )*
            $(
                $(#[$ometa])*
                #[serde(default)]
                $ovis $ofield: $oty,
            )*
        }
    };
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            fields [
                $(
                    $(#[$rmeta:meta])*
                    $rvis:vis $rfield:ident : $rty:ty
                ),* $(,)?
            ]
            defaults [
                $(
                    $(#[$ometa:meta])*
                    $ovis:vis $ofield:ident : $oty:ty
                ),* $(,)?
            ]
        }
    ) => {
        $(#[$meta])*
        $vis struct $name {
            $(
                $(#[$rmeta])*
                $rvis $rfield: $rty,
            )*
            $(
                $(#[$ometa])*
                #[serde(default)]
                $ovis $ofield: $oty,
            )*
        }
    };
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            required (
                $(
                    $(#[$rmeta:meta])*
                    $rvis:vis $rfield:ident : $rty:ty
                ),* $(,)?
            )
            optional (
                $(
                    $(#[$ometa:meta])*
                    $ovis:vis $ofield:ident : $oty:ty
                ),* $(,)?
            )
        }
    ) => {
        $(#[$meta])*
        $vis struct $name {
            $(
                $(#[$rmeta])*
                $rvis $rfield: $rty,
            )*
            $(
                $(#[$ometa])*
                #[serde(default)]
                $ovis $ofield: $oty,
            )*
        }
    };
}
