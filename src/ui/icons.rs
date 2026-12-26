//! The icons, drawn for G-Matrix as SVG on a 24 by 24 grid.
//!
//! `@f` is a solid shape and `@t` a faint one. Everything is white and gets its color when drawn.
use eframe::egui::{Color32, ColorImage, Context, Id, Mesh, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions, emath::Rot2, pos2, vec2};
use resvg::{tiny_skia, usvg};

macro_rules! icons {
    ($($name:ident => $body:expr,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Icon { $($name),* }
        #[cfg(test)]
        const ALL: &[Icon] = &[$(Icon::$name),*];
        fn body(icon: Icon) -> &'static str {
            match icon { $(Icon::$name => $body),* }
        }
    };
}
icons! {
    Home => "<path @t d='M5.5 10 12 4.6 18.5 10V20.2H14.2V14.5H9.8V20.2H5.5z'/><path d='M2.8 11.4 12 3.6 21.2 11.4'/><path d='M5.5 11.6V20.2H9.8V14.5H14.2V20.2H18.5V11.6'/>",
    Devices => "<path @t d='M3 4H20.5V11H13.5L12 12.5V16.5H3z'/><path d='M10.6 16.5H3V4H20.5V9.8M6.5 20.2h4.6'/><circle cx='17' cy='16.6' r='4.4'/><circle @f cx='17' cy='16.6' r='1.5'/>",
    Aura => "<path d='M12 3.4 21.4 19.6H2.6z'/><path @f d='M12 9.6 16.2 16.8H7.8z'/>",
    Profiles => "<g stroke-width='1.8'><path d='M5 2.8V7M5 13.6V21.2M12 2.8V11.4M12 18V21.2M19 2.8V4.8M19 11.4V21.2'/></g><rect @f x='2.6' y='8.3' width='4.8' height='4'/><rect @f x='9.6' y='12.7' width='4.8' height='4'/><rect @f x='16.6' y='6.1' width='4.8' height='4'/>",
    Macro => "<path @t d='M7 3.4H20.6V17L17 20.6H3.4V7z'/><path d='M7 3.4H20.6V17L17 20.6H3.4V7z'/><g stroke-width='2'><path d='M8 16.2V9L12 13.2 16 9V16.2'/></g>",
    Library => "<path @t d='M2.4 4.8H9.4L11.6 7.4H21.6V19.6H2.4z'/><path d='M2.4 4.8H9.4L11.6 7.4H21.6V19.6H2.4z'/><g stroke-width='1.9'><path d='M8.2 10.8v5.4M5.5 13.5h5.4'/></g><circle @f cx='15' cy='14.9' r='1.2'/><circle @f cx='17.9' cy='12.1' r='1.2'/>",
    Display => "<path d='M5.4 3.6H21.6V14L18.6 17H2.4V6.6z'/><path @t d='M13.4 5.4H19.8V13.2L17.8 15.2H8z'/><path d='M12 17v3.4M7.4 20.6h9.2'/>",
    Features => "<path @t d='M3 3h7.4v7.4H3z'/><path d='M3 3h7.4v7.4H3z'/><path @t d='M3 13.6h7.4V21H3z'/><path d='M3 13.6h7.4V21H3z'/><path @f d='M17.3 2.2 21.8 6.7 17.3 11.2 12.8 6.7z'/><g stroke-width='2'><path d='M17.3 13.4v7.8M13.4 17.3h7.8'/></g>",
    Settings => "<path @t d='M10.12 4.95L10.36 2.44L13.64 2.44L13.88 4.95L15.66 5.68L17.6 4.08L19.92 6.4L18.32 8.34L19.05 10.12L21.56 10.36L21.56 13.64L19.05 13.88L18.32 15.66L19.92 17.6L17.6 19.92L15.66 18.32L13.88 19.05L13.64 21.56L10.36 21.56L10.12 19.05L8.34 18.32L6.4 19.92L4.08 17.6L5.68 15.66L4.95 13.88L2.44 13.64L2.44 10.36L4.95 10.12L5.68 8.34L4.08 6.4L6.4 4.08L8.34 5.68z'/><path d='M10.12 4.95L10.36 2.44L13.64 2.44L13.88 4.95L15.66 5.68L17.6 4.08L19.92 6.4L18.32 8.34L19.05 10.12L21.56 10.36L21.56 13.64L19.05 13.88L18.32 15.66L19.92 17.6L17.6 19.92L15.66 18.32L13.88 19.05L13.64 21.56L10.36 21.56L10.12 19.05L8.34 18.32L6.4 19.92L4.08 17.6L5.68 15.66L4.95 13.88L2.44 13.64L2.44 10.36L4.95 10.12L5.68 8.34L4.08 6.4L6.4 4.08L8.34 5.68z'/><circle cx='12' cy='12' r='3.1'/>",
    Windows => "<path @t d='M3 3h7.8v7.8H3z'/><path d='M3 3h7.8v7.8H3z'/><path @t d='M13.2 3H21v7.8h-7.8z'/><path d='M13.2 3H21v7.8h-7.8z'/><path @t d='M3 13.2h7.8V21H3z'/><path d='M3 13.2h7.8V21H3z'/><path @t d='M13.2 13.2H21V21h-7.8z'/><path d='M13.2 13.2H21V21h-7.8z'/>",
    Silent => "<path @t d='M20.8 3.2C11 3.6 4.9 7.2 4.5 13c-.3 4 2.4 6.4 6.6 5.9C17 18.2 20.7 12.5 20.8 3.2z'/><path d='M20.8 3.2C11 3.6 4.9 7.2 4.5 13c-.3 4 2.4 6.4 6.6 5.9C17 18.2 20.7 12.5 20.8 3.2z'/><g stroke-width='1.9'><path d='M2.8 21.6 14.6 9.6'/></g>",
    Performance => "<g stroke-width='1.9'><path d='M5.4 19.2A9 9 0 1 1 18.6 19.2'/></g><path @t d='M7 17.6A6.8 6.8 0 1 1 17 17.6z'/><path @f d='M19 5.8 13.9 14.5A2.3 2.3 0 1 1 10.5 11.9z'/>",
    Turbo => "<path @t d='M21 3C15 3.1 11 5.6 7.8 10.8L13.2 16.2C18.4 13 20.9 9 21 3z'/><path d='M21 3C15 3.1 11 5.6 7.8 10.8L13.2 16.2C18.4 13 20.9 9 21 3z'/><circle @f cx='15.4' cy='8.6' r='1.8'/><path d='M9.4 8.8 5.3 9.3 2.7 12.6 7.8 10.8M15.2 14.6 14.7 18.7 11.4 21.3 13.2 16.2'/><path @f d='M7 14.2 9.8 17 2.8 21.2z'/>",
    Manual => "<path d='M3.9 2.8V7.2L7.2 10 10.5 7.2V2.8'/><g stroke-width='2.8'><path d='M7.2 9.6V21.2'/></g><g stroke-width='2'><path d='M17 2.8V11.5'/></g><path @t d='M14.5 11.8h5V21.2h-5z'/><path d='M14.5 11.8h5V21.2h-5z'/>",
    Function => "<path @t d='M6.6 3H21V17.4L17.4 21H3V6.6z'/><path d='M6.6 3H21V17.4L17.4 21H3V6.6z'/><g stroke-width='1.8'><path d='M7 16V8.7H11.3M7 12.3H10.6M13.3 16V8.7L17.2 16V8.7'/></g>",
    Touchpad => "<path d='M5.6 4.4H21.6V16.4L18.4 19.6H2.4V7.6z'/><path @t d='M2.4 14.2H12V19.6H2.4z'/><path d='M2.4 14.2H21.6M12 14.2V19.6'/>",
    Sound => "<path @t d='M2.4 9.2H6.2L11.4 4.6V19.4L6.2 14.8H2.4z'/><path d='M2.4 9.2H6.2L11.4 4.6V19.4L6.2 14.8H2.4z'/><g stroke-width='1.9'><path d='M14.4 9.2C15.6 11 15.6 13 14.4 14.8M17.3 6.8C19.5 10 19.5 14 17.3 17.2M20.2 4.4C23.3 9 23.3 15 20.2 19.6'/></g>",
    Screen => "<path @t d='M5.6 3H21.6V13.8L18.4 17H2.4V6.2z'/><path d='M5.6 3H21.6V13.8L18.4 17H2.4V6.2z'/><path d='M12 17V20.6M7.4 20.8H16.6'/><g stroke-width='1.6'><path d='M6.6 6.8V13.2M6.6 10H10.4M10.4 6.8V13.2M13.2 7.2H17.3L13.2 12.8H17.5'/></g>",
    Sync => "<g stroke-width='1.9'><path d='M3.8 12.5A8.3 8.3 0 0 1 17.4 5.8M20.2 11.5A8.3 8.3 0 0 1 6.6 18.2'/></g><path @f d='M20.8 2.8V9.2H14.4z'/><path @f d='M3.2 21.2V14.8H9.6z'/><path @f d='M13.3 7.2 8.7 13H11.5L10.7 16.8 15.3 11H12.5z'/>",
    Key => "<path @t d='M6.6 3H21V17.4L17.4 21H3V6.6z'/><path d='M6.6 3H21V17.4L17.4 21H3V6.6z'/><path @f d='M13.6 6 7.8 13H11.4L10.4 18 16.2 11H12.6z'/>",
    Speed => "<path @t d='M10.6 4.2 21.4 12 10.6 19.8 13.8 12z'/><path d='M10.6 4.2 21.4 12 10.6 19.8 13.8 12z'/><g stroke-width='1.9'><path d='M1.8 7.8H8.8M4.2 12H10.2M1.8 16.2H8.8'/></g>",
    Lid => "<path @t d='M3.2 16.6H20.8L22.2 20.4H1.8z'/><path d='M3.2 16.6H20.8L22.2 20.4H1.8z'/><g stroke-width='2.4'><path d='M3.4 13.4 18.2 4.6'/></g><path d='M20.6 6.6C21.7 8.9 21.7 11.3 20.7 13.6'/>",
    Chip => "<path @t d='M7.4 4.8H16.6L19.2 7.4V16.6L16.6 19.2H7.4L4.8 16.6V7.4z'/><path d='M7.4 4.8H16.6L19.2 7.4V16.6L16.6 19.2H7.4L4.8 16.6V7.4z'/><path d='M8.5 4.8V1.8M12 4.8V1.8M15.5 4.8V1.8M8.5 19.2v3M12 19.2v3M15.5 19.2v3M4.8 8.5h-3M4.8 12h-3M4.8 15.5h-3M19.2 8.5h3M19.2 12h3M19.2 15.5h3'/><path @f d='M9.6 8.4H14.4L15.6 9.6V14.4L14.4 15.6H9.6L8.4 14.4V9.6z'/>",
    Bolt => "<path @t d='M7.4 4.8H16.6L19.2 7.4V16.6L16.6 19.2H7.4L4.8 16.6V7.4z'/><path d='M7.4 4.8H16.6L19.2 7.4V16.6L16.6 19.2H7.4L4.8 16.6V7.4z'/><path d='M8.5 4.8V1.8M12 4.8V1.8M15.5 4.8V1.8M8.5 19.2v3M12 19.2v3M15.5 19.2v3M4.8 8.5h-3M4.8 12h-3M4.8 15.5h-3M19.2 8.5h3M19.2 12h3M19.2 15.5h3'/><path @f d='M13.5 5.8 7.9 12.8H11.3L10.3 18.2 16.1 11H12.7z'/>",
    Leaf => "<path @t d='M7.4 4.8H16.6L19.2 7.4V16.6L16.6 19.2H7.4L4.8 16.6V7.4z'/><path d='M7.4 4.8H16.6L19.2 7.4V16.6L16.6 19.2H7.4L4.8 16.6V7.4z'/><path d='M8.5 4.8V1.8M12 4.8V1.8M15.5 4.8V1.8M8.5 19.2v3M12 19.2v3M15.5 19.2v3M4.8 8.5h-3M4.8 12h-3M4.8 15.5h-3M19.2 8.5h3M19.2 12h3M19.2 15.5h3'/><path @f d='M16.6 7.2C11 7.4 7.8 9.4 7.6 12.8 7.5 13.9 7.8 14.8 8.4 15.5L7.2 16.8 8.3 17.8 9.6 16.4C13.8 17 16.7 13 16.6 7.2z'/>",
    Auto => "<path @t d='M7.4 4.8H16.6L19.2 7.4V16.6L16.6 19.2H7.4L4.8 16.6V7.4z'/><path d='M7.4 4.8H16.6L19.2 7.4V16.6L16.6 19.2H7.4L4.8 16.6V7.4z'/><path d='M8.5 4.8V1.8M12 4.8V1.8M15.5 4.8V1.8M8.5 19.2v3M12 19.2v3M15.5 19.2v3M4.8 8.5h-3M4.8 12h-3M4.8 15.5h-3M19.2 8.5h3M19.2 12h3M19.2 15.5h3'/><g stroke-width='1.7'><path d='M8.1 12.5A3.9 3.9 0 0 1 14.2 8.8M15.9 11.5A3.9 3.9 0 0 1 9.8 15.2'/></g><path @f d='M16.3 7V10.9H12.4z'/><path @f d='M7.7 17V13.1H11.6z'/>",
    Fixed => "<g stroke-width='2.3'><circle cx='12' cy='12' r='9'/></g><circle @f cx='12' cy='12' r='3.7'/>",
    Breath => "<g stroke-width='2.3'><path d='M1.4 14.8H6.4L10 5.8 14.7 19 17.7 11.8H22.6'/></g>",
    Strobe => "<g stroke-width='2.3'><path d='M8.3 6.2 14.1 12 8.3 17.8 2.5 12z'/></g><path @f d='M17.2 6.8 22.4 12 17.2 17.2 14.6 14.6 17.2 12 14.6 9.4z'/>",
    Cycle => "<g stroke-width='2.3'><path d='M12 3A9 9 0 0 0 4.8 17.4M12 21A9 9 0 0 0 19.2 6.6'/></g><circle @f cx='12' cy='12' r='3.5'/>",
    Wave => "<g stroke-width='2.2'><path d='M2.2 18.2A9.8 9.8 0 0 1 21.8 18.2M6.2 18.2A5.8 5.8 0 0 1 17.8 18.2'/></g><path @f d='M9.8 18.2A2.2 2.2 0 0 1 14.2 18.2z'/>",
    Zones => "<g @f><rect x='2' y='6.5' width='4.4' height='11' fill-opacity='1'/><rect x='7.2' y='6.5' width='4.4' height='11' fill-opacity='0.7'/><rect x='12.4' y='6.5' width='4.4' height='11' fill-opacity='0.42'/><rect x='17.6' y='6.5' width='4.4' height='11' fill-opacity='0.2'/></g>",
    Heat => "<path @t d='M9 13.4V5A3 3 0 0 1 15 5V13.4A5 5 0 1 1 9 13.4z'/><path d='M9 13.4V5A3 3 0 0 1 15 5V13.4A5 5 0 1 1 9 13.4z'/><circle @f cx='12' cy='17.4' r='2.7'/><g stroke-width='2.2'><path d='M12 16.5V8.6'/></g><g stroke-width='1.6'><path d='M18 4.8H21.4M18 8.6H20.4M18 12.4H21.4'/></g>",
    Battery => "<path @t d='M2.4 6.8h17v10.4h-17z'/><path d='M2.4 6.8h17v10.4h-17z'/><rect @f x='20.6' y='9.8' width='1.8' height='4.4'/><rect @f x='4.8' y='9.2' width='2.8' height='5.6'/><rect @f x='8.8' y='9.2' width='2.8' height='5.6'/><rect @f x='12.8' y='9.2' width='2.8' height='5.6'/>",
    Ambient => "<g stroke-width='2.1'><path d='M3 8.4V4.5H7M9.8 4.5H14.2M17 4.5H21V8.4M21 10.9V12.6M3 11V13.8M3 16.3V19.5H7M9.8 19.5H13M18 14.6V22.4M14.1 18.5H21.9'/></g>",
    Racing => "<path d='M4.6 21.8V3.4'/><path @t d='M4.6 3.4H20.6L17.8 8.4 20.6 13.4H4.6z'/><path d='M4.6 3.4H20.6L17.8 8.4 20.6 13.4H4.6z'/><path @f d='M8 3.4H11.5V6.7H8zM4.6 6.7H8V10.1H4.6zM11.5 6.7H15V10.1H11.5zM8 10.1H11.5V13.4H8zM15 3.4H18.5V6.7H15zM15 10.1H18.5V13.4H15z'/>",
    Mountain => "<path @t d='M3.2 19.6 9.2 8.6 12.8 14.6 15.2 11.4 20.8 19.6z'/><path d='M3.2 19.6 9.2 8.6 12.8 14.6 15.2 11.4 20.8 19.6z'/><circle @f cx='17.6' cy='5.8' r='2.2'/>",
    Shield => "<path @t d='M12 2.6 20.2 5.6V11.6C20.2 16.4 17 19.8 12 21.6 7 19.8 3.8 16.4 3.8 11.6V5.6z'/><path d='M12 2.6 20.2 5.6V11.6C20.2 16.4 17 19.8 12 21.6 7 19.8 3.8 16.4 3.8 11.6V5.6z'/><g stroke-width='2'><path d='M8 9.2 12 12.2 16 9.2M8 13.4 12 16.4 16 13.4'/></g>",
    Target => "<circle cx='12' cy='12' r='7'/><g stroke-width='2'><path d='M12 1.8V7.6M12 16.4V22.2M1.8 12H7.6M16.4 12H22.2'/></g><circle @f cx='12' cy='12' r='1.6'/>",
    Film => "<path @t d='M3 10H21V20.4H3z'/><path d='M3 10H21V20.4H3z'/><path d='M3 10 2.2 6.4 19.8 2.8 20.6 6.3 3 10M7.6 5.3 10.1 8.5M13.3 4.2 15.8 7.3'/><path @f d='M10.2 12.6 14.9 15.2 10.2 17.8z'/>",
    Eye => "<path @t d='M1.8 12C4.6 7.6 8 5.4 12 5.4S19.4 7.6 22.2 12C19.4 16.4 16 18.6 12 18.6S4.6 16.4 1.8 12z'/><path d='M1.8 12C4.6 7.6 8 5.4 12 5.4S19.4 7.6 22.2 12C19.4 16.4 16 18.6 12 18.6S4.6 16.4 1.8 12z'/><circle @f cx='12' cy='12' r='3.4'/>",
    Diamond => "<path @t d='M8.4 9.8H15.6L12 21z'/><path d='M6.4 3.8H17.6L22.2 9.8 12 21 1.8 9.8zM1.8 9.8H22.2M12 21 8.4 9.8 12 3.8 15.6 9.8z'/>",
    Book => "<path @t d='M12 6.2C9.5 4.5 6 3.9 2.6 4.2V18.2C6 17.9 9.5 18.5 12 20.2z'/><path d='M12 6.2C9.5 4.5 6 3.9 2.6 4.2V18.2C6 17.9 9.5 18.5 12 20.2 14.5 18.5 18 17.9 21.4 18.2V4.2C18 3.9 14.5 4.5 12 6.2zM12 6.2V20.2'/>",
    Mouse => "<path @t d='M12 2.4C8.6 2.4 6 5 6 8.4V10H12z'/><rect x='6' y='2.4' width='12' height='19.2' rx='6'/><path d='M6 10H18M12 2.4V4.6'/><rect @f x='11' y='5.2' width='2' height='3.4'/>",
    Keyboard => "<path @t d='M3.6 5.6H22.4V16.6L20.6 18.4H1.6V7.6z'/><path d='M3.6 5.6H22.4V16.6L20.6 18.4H1.6V7.6z'/><path @f d='M5 8h1.9v1.9h-1.9zM8.1 8h1.9v1.9h-1.9zM11.2 8h1.9v1.9h-1.9zM14.3 8h1.9v1.9h-1.9zM17.4 8h2.4v1.9h-2.4zM5 11.05h3v1.9h-3zM9.2 11.05h1.9v1.9h-1.9zM12.3 11.05h1.9v1.9h-1.9zM15.4 11.05h4.4v1.9h-4.4zM5 14.1h1.9v1.9h-1.9zM8.1 14.1h8.1v1.9h-8.1zM17.4 14.1h2.4v1.9h-2.4z'/>",
    Starry => "<circle cx='12' cy='12' r='9' stroke-width='2.2' stroke-dasharray='8.4 5.737' stroke-dashoffset='-2.87'/><path @f d='M12 6.6 13.7 10.3 17.4 12 13.7 13.7 12 17.4 10.3 13.7 6.6 12 10.3 10.3z'/><circle @f cx='12' cy='3' r='1.2'/><circle @f cx='12' cy='21' r='1.2'/><circle @f cx='3' cy='12' r='1.2'/><circle @f cx='21' cy='12' r='1.2'/>",
    Music => "<g stroke-width='2.3'><path d='M2.6 20V14.2M6.36 20V8.8M10.12 20V11.6M13.88 20V4M17.64 20V9.6M21.4 20V13.4'/></g>",
    Pulse => "<circle @f cx='12' cy='12' r='2.8'/><g stroke-width='2.1'><path d='M7.8 7.8A6 6 0 0 0 7.8 16.2M16.2 7.8A6 6 0 0 1 16.2 16.2M4.7 4.7A10.3 10.3 0 0 0 4.7 19.3M19.3 4.7A10.3 10.3 0 0 1 19.3 19.3'/></g>",
    Gradient => "<path d='M2.4 6.5H21.6V17.5H2.4z'/><g @f><rect x='4.6' y='8.7' width='2.98' height='6.6' fill-opacity='1'/><rect x='7.56' y='8.7' width='2.98' height='6.6' fill-opacity='0.76'/><rect x='10.52' y='8.7' width='2.98' height='6.6' fill-opacity='0.54'/><rect x='13.48' y='8.7' width='2.98' height='6.6' fill-opacity='0.34'/><rect x='16.44' y='8.7' width='2.98' height='6.6' fill-opacity='0.16'/></g>",
    Off => "<g stroke-width='2.3'><circle cx='12' cy='12' r='9'/><path d='M5.8 5.8 18.2 18.2'/></g>",
    Menu => "<g stroke-width='1.8'><path d='M3.4 6.4H20.6M3.4 12H20.6M3.4 17.6H20.6'/></g>",
    Plug => "<path @t d='M2.4 6.8h17v10.4h-17z'/><path d='M2.4 6.8h17v10.4h-17z'/><rect @f x='20.6' y='9.8' width='1.8' height='4.4'/><path @f d='M12.4 6 6.6 12.8H10.1L9 18 14.9 11.2H11.4z'/>",
    Gauge => "<path @t d='M5.4 3.8H21.6V17L18.4 20.2H2.4V6.8z'/><path d='M5.4 3.8H21.6V17L18.4 20.2H2.4V6.8z'/><g stroke-width='2'><path d='M6.8 16.4V13M10.3 16.4V8M13.8 16.4V11M17.3 16.4V6.8'/></g>",
    Fan => "<g @f><path transform='rotate(0 12 12)' d='M12.2 9.8C10 8 9.7 4.4 12.4 2.3 15.8 1.9 18 5.2 16.5 8.2 15.6 9.7 14 10.3 12.2 9.8z'/><path transform='rotate(90 12 12)' d='M12.2 9.8C10 8 9.7 4.4 12.4 2.3 15.8 1.9 18 5.2 16.5 8.2 15.6 9.7 14 10.3 12.2 9.8z'/><path transform='rotate(180 12 12)' d='M12.2 9.8C10 8 9.7 4.4 12.4 2.3 15.8 1.9 18 5.2 16.5 8.2 15.6 9.7 14 10.3 12.2 9.8z'/><path transform='rotate(270 12 12)' d='M12.2 9.8C10 8 9.7 4.4 12.4 2.3 15.8 1.9 18 5.2 16.5 8.2 15.6 9.7 14 10.3 12.2 9.8z'/><circle cx='12' cy='12' r='1.7'/></g>",
    Mic => "<g><rect @t x='8.4' y='2.6' width='7.2' height='11.4' rx='3.6'/><rect x='8.4' y='2.6' width='7.2' height='11.4' rx='3.6'/></g><path stroke-width='1.8' d='M4.8 10.8A7.2 7.2 0 0 0 19.2 10.8M12 18V21.2M7.6 21.2H16.4'/>",
    Record => "<circle cx='12' cy='12' r='9'/><circle @f cx='12' cy='12' r='5.2'/>",
    Stop => "<path @f d='M4.6 4.6H19.4V19.4H4.6z'/>",
    Play => "<path @f d='M5.4 3.2 20.6 12 5.4 20.8z'/>",
    Trash => "<path @t d='M5.8 6.6H18.2L17.2 20.8H6.8z'/><path stroke-width='1.8' d='M3.6 6.4H20.4M9 6V3.2H15V6M5.8 6.6 6.8 20.8H17.2L18.2 6.6M10 10.2V17M14 10.2V17'/>",
    Search => "<circle cx='10.4' cy='10.4' r='6.8' stroke-width='2.2'/><path stroke-width='2.6' d='M15.2 15.2 21.2 21.2'/>",
    Plus => "<path stroke-width='2.8' d='M12 3.6V20.4M3.6 12H20.4'/>",
    Down => "<path stroke-width='2.6' d='M12 3.4V19M5 12.2 12 19.2 19 12.2'/>",
    Up => "<path stroke-width='2.6' d='M12 20.6V5M5 11.8 12 4.8 19 11.8'/>",
    Balance => "<path @t d='M2.4 6.8h17v10.4h-17z'/><path d='M2.4 6.8h17v10.4h-17z'/><rect @f x='20.6' y='9.8' width='1.8' height='4.4'/><rect @f x='4.8' y='9.2' width='2.8' height='5.6'/><rect @f x='8.8' y='9.2' width='2.8' height='5.6'/><path stroke-width='1.2' d='M13.4 9.8h1.6v4.4h-1.6z'/>",
    Care => "<path @t d='M2.4 6.8h17v10.4h-17z'/><path d='M2.4 6.8h17v10.4h-17z'/><rect @f x='20.6' y='9.8' width='1.8' height='4.4'/><path @f d='M10.9 15.8 7.2 12.2A2.2 2.2 0 0 1 10.3 9.1L10.9 9.7 11.5 9.1A2.2 2.2 0 0 1 14.6 12.2z'/>",
    Check => "<g stroke-width='2.8'><path d='M4 12.4 9.6 18 20 6.4'/></g>",
}

/// The icon as white pixels, `px` wide and high.
fn render(icon: Icon, px: u32) -> Option<ColorImage> {
    let body = body(icon)
        .replace("@f", "fill='#fff' stroke='none'")
        .replace("@t", "fill='#fff' fill-opacity='.2' stroke='none'");
    let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><g fill='none' stroke='#fff' stroke-width='1.6'>{body}</g></svg>");
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let mut map = tiny_skia::Pixmap::new(px, px)?;
    let k = px as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut map.as_mut());
    Some(ColorImage::from_rgba_premultiplied([px as usize; 2], map.data()))
}

const WHOLE: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

fn texture(ctx: &Context, icon: Icon, px: u32) -> Option<TextureHandle> {
    let id = Id::unique(("icon", icon, px));
    if let Some(found) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(found);
    }
    let made = ctx.load_texture(format!("{icon:?} {px}"), render(icon, px)?, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, made.clone()));
    Some(made)
}

pub fn draw(painter: &Painter, center: Pos2, size: f32, icon: Icon, color: Color32) {
    draw_scaled(painter, center, size, 1.0, icon, color);
}

/// Draws an icon turned by `angle`, in radians.
pub fn draw_turned(painter: &Painter, center: Pos2, size: f32, angle: f32, icon: Icon, color: Color32) {
    let px = (size * painter.pixels_per_point()).round().clamp(1.0, 1024.0);
    let Some(texture) = texture(painter.ctx(), icon, px as u32) else { return };
    let mut mesh = Mesh::with_texture(texture.id());
    mesh.add_rect_with_uv(Rect::from_center_size(center, vec2(size, size)), WHOLE, color);
    mesh.rotate(Rot2::from_angle(angle), center);
    painter.add(Shape::mesh(mesh));
}

/// Draws the picture for `size` larger or smaller, so growing needs no new picture for each step.
pub fn draw_scaled(painter: &Painter, center: Pos2, size: f32, scale: f32, icon: Icon, color: Color32) {
    let dots = painter.pixels_per_point();
    let px = (size * dots).round().clamp(1.0, 1024.0);
    let Some(texture) = texture(painter.ctx(), icon, px as u32) else { return };
    let mut area = Rect::from_center_size(center, vec2(px, px) / dots * scale);
    if scale == 1.0 {
        // On whole pixels the picture stays sharp.
        let snap = |v: f32| (v * dots).round() / dots;
        area = Rect::from_min_size(pos2(snap(area.left()), snap(area.top())), area.size());
    }
    painter.image(texture.id(), area, WHOLE, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every icon is valid, fills its space, and is not cut off at the edge.
    #[test]
    fn icons_draw() {
        let px = 48usize;
        let mut wrong = vec![];
        for icon in ALL {
            let image = render(*icon, px as u32).unwrap_or_else(|| panic!("{icon:?} is not valid"));
            let inked = |x: usize, y: usize| image.pixels()[y * px + x].a() > 40;
            let columns = (0..px).filter(|x| (0..px).any(|y| inked(*x, y))).count();
            let edge = (0..px).any(|i| inked(i, 0) || inked(i, px - 1) || inked(0, i) || inked(px - 1, i));
            if columns < px / 2 || edge {
                wrong.push((icon, columns, edge));
            }
        }
        if let Ok(path) = std::env::var("GMATRIX_ICON_SHEET") {
            let size = 96usize;
            let out: Vec<u8> = ALL.iter().flat_map(|i| render(*i, size as u32).unwrap().pixels().to_vec()).map(|c| c.r()).collect();
            std::fs::write(path, out).unwrap();
        }
        assert!(wrong.is_empty(), "too narrow or cut off: {wrong:?}");
    }
}
