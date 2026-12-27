//! How the window is drawn on a computer with NVIDIA's own Linux driver (Step 10bs). The web view
//! (WebKitGTK) crashes inside that driver, so there the app draws with Mesa on the processor. It
//! used to be set in one menu entry only; now every way of starting the app has it.

/// Set once the choice is made. `COACH_DRAWING=as-is` before the start leaves everything alone.
pub const CHOICE: &str = "COACH_DRAWING";

/// Mesa's own entry in the list of drawing libraries.
pub const MESA_ENTRY: &str = "/usr/share/glvnd/egl_vendor.d/50_mesa.json";

/// NVIDIA's driver is loaded when this file is there.
pub const NVIDIA_DRIVER: &str = "/proc/driver/nvidia/version";

/// What to set before the window opens; empty when nothing has to change. `set` tells whether a
/// variable has a value already: a player's own choice is never replaced.
pub fn wanted(
    nvidia: bool,
    mesa: bool,
    set: impl Fn(&str) -> bool,
) -> Vec<(&'static str, &'static str)> {
    if !nvidia || set(CHOICE) {
        return Vec::new();
    }
    let mut out = vec![
        ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
        ("WEBKIT_DISABLE_COMPOSITING_MODE", "1"),
    ];
    if mesa {
        out.extend([
            ("__EGL_VENDOR_LIBRARY_FILENAMES", MESA_ENTRY),
            ("__GLX_VENDOR_LIBRARY_NAME", "mesa"),
            ("LIBGL_ALWAYS_SOFTWARE", "1"),
        ]);
    }
    out.retain(|(name, _)| !set(name));
    out.push((CHOICE, "mesa"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10bs_19_an_nvidia_computer_gets_the_safe_drawing_from_every_start() {
        let names = |v: Vec<(&'static str, &'static str)>| -> Vec<&str> {
            v.into_iter().map(|(n, _)| n).collect()
        };
        let none = |_: &str| false;
        assert_eq!(wanted(false, true, none), Vec::new(), "no such driver");
        assert_eq!(
            names(wanted(true, true, none)),
            [
                "WEBKIT_DISABLE_DMABUF_RENDERER",
                "WEBKIT_DISABLE_COMPOSITING_MODE",
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                "__GLX_VENDOR_LIBRARY_NAME",
                "LIBGL_ALWAYS_SOFTWARE",
                CHOICE
            ]
        );
        // without Mesa's entry, pointing at it would leave no drawing library at all
        assert_eq!(
            names(wanted(true, false, none)),
            [
                "WEBKIT_DISABLE_DMABUF_RENDERER",
                "WEBKIT_DISABLE_COMPOSITING_MODE",
                CHOICE
            ]
        );
        // set already: by the player, or by this very function before the app started itself again
        assert_eq!(wanted(true, true, |n| n == CHOICE), Vec::new());
        assert!(
            !names(wanted(true, true, |n| n == "LIBGL_ALWAYS_SOFTWARE"))
                .contains(&"LIBGL_ALWAYS_SOFTWARE")
        );
    }
}
