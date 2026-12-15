/// A page of the Settings application of Windows.
#[derive(Debug, Clone, Copy)]
pub struct SettingsPage {
    /// Address that opens it, after `ms-settings:`.
    pub page: &'static str,
    /// Title in Spanish.
    pub spanish: &'static str,
    /// Title in English.
    pub english: &'static str,
    /// Other ways of calling it, in both languages.
    pub keywords: &'static [&'static str],
}

/// Pages that Microsoft documents for Windows 11, the most useful ones.
/// <https://learn.microsoft.com/windows/apps/develop/launch/launch-settings>
pub const SETTINGS: &[SettingsPage] = &[
    page(
        "display",
        "Pantalla",
        "Display",
        &[
            "resolución",
            "escala",
            "brillo",
            "monitor",
            "resolution",
            "scale",
            "brightness",
        ],
    ),
    page(
        "nightlight",
        "Luz nocturna",
        "Night light",
        &["luz azul", "blue light"],
    ),
    page(
        "sound",
        "Sonido",
        "Sound",
        &[
            "audio",
            "volumen",
            "altavoces",
            "micrófono",
            "volume",
            "speakers",
        ],
    ),
    page(
        "apps-volume",
        "Mezclador de volumen",
        "Volume mixer",
        &["volumen por aplicación"],
    ),
    page(
        "notifications",
        "Notificaciones",
        "Notifications",
        &["avisos", "no molestar", "do not disturb"],
    ),
    page(
        "powersleep",
        "Energía y suspensión",
        "Power and sleep",
        &["batería", "apagar pantalla", "battery"],
    ),
    page(
        "storagesense",
        "Almacenamiento",
        "Storage",
        &["disco", "espacio libre", "disk space"],
    ),
    page(
        "multitasking",
        "Multitarea",
        "Multitasking",
        &["acoplar ventanas", "snap windows", "alt tab"],
    ),
    page(
        "project",
        "Proyectar en este equipo",
        "Projecting to this PC",
        &[],
    ),
    page(
        "clipboard",
        "Portapapeles",
        "Clipboard",
        &["historial de copiar", "copy history"],
    ),
    page("remotedesktop", "Escritorio remoto", "Remote Desktop", &[]),
    page(
        "about",
        "Información del equipo",
        "About this PC",
        &[
            "especificaciones",
            "versión de windows",
            "nombre del equipo",
            "specifications",
        ],
    ),
    page(
        "bluetooth",
        "Bluetooth y dispositivos",
        "Bluetooth and devices",
        &["auriculares", "emparejar", "headphones", "pair"],
    ),
    page(
        "printers",
        "Impresoras y escáneres",
        "Printers and scanners",
        &["imprimir", "print"],
    ),
    page(
        "mousetouchpad",
        "Mouse",
        "Mouse",
        &["ratón", "puntero", "pointer"],
    ),
    page(
        "devices-touchpad",
        "Panel táctil",
        "Touchpad",
        &["gestos", "gestures"],
    ),
    page(
        "typing",
        "Escritura",
        "Typing",
        &["autocorrección", "autocorrect"],
    ),
    page("autoplay", "Reproducción automática", "AutoPlay", &[]),
    page("usb", "USB", "USB", &[]),
    page(
        "network-status",
        "Red e internet",
        "Network and internet",
        &["conexión", "connection"],
    ),
    page(
        "network-wifi",
        "Wi-Fi",
        "Wi-Fi",
        &["red inalámbrica", "wireless"],
    ),
    page(
        "network-ethernet",
        "Ethernet",
        "Ethernet",
        &["red por cable", "dirección ip", "wired"],
    ),
    page("network-vpn", "VPN", "VPN", &[]),
    page("network-airplanemode", "Modo avión", "Airplane mode", &[]),
    page(
        "network-mobilehotspot",
        "Zona con cobertura inalámbrica móvil",
        "Mobile hotspot",
        &["compartir internet", "share internet"],
    ),
    page("network-proxy", "Proxy", "Proxy", &[]),
    page(
        "personalization-background",
        "Fondo de pantalla",
        "Desktop background",
        &["fondo de escritorio", "wallpaper"],
    ),
    page(
        "personalization-colors",
        "Colores",
        "Colors",
        &[
            "modo oscuro",
            "modo claro",
            "dark mode",
            "light mode",
            "transparencia",
        ],
    ),
    page(
        "themes",
        "Temas",
        "Themes",
        &["iconos del escritorio", "desktop icons"],
    ),
    page(
        "lockscreen",
        "Pantalla de bloqueo",
        "Lock screen",
        &["protector de pantalla", "screen saver"],
    ),
    page("personalization-start", "Menú Inicio", "Start menu", &[]),
    page(
        "taskbar",
        "Barra de tareas",
        "Taskbar",
        &["bandeja", "system tray"],
    ),
    page("fonts", "Fuentes", "Fonts", &["tipografías", "letra"]),
    page(
        "appsfeatures",
        "Aplicaciones instaladas",
        "Installed apps",
        &[
            "desinstalar",
            "quitar programas",
            "uninstall",
            "remove programs",
        ],
    ),
    page(
        "defaultapps",
        "Aplicaciones predeterminadas",
        "Default apps",
        &[
            "abrir con",
            "navegador predeterminado",
            "open with",
            "default browser",
        ],
    ),
    page(
        "startupapps",
        "Aplicaciones de inicio",
        "Startup apps",
        &["arranque", "boot"],
    ),
    page(
        "optionalfeatures",
        "Características opcionales",
        "Optional features",
        &[],
    ),
    page(
        "yourinfo",
        "Tu cuenta",
        "Your account",
        &["usuario", "foto de perfil", "user", "profile picture"],
    ),
    page(
        "signinoptions",
        "Opciones de inicio de sesión",
        "Sign-in options",
        &["contraseña", "pin", "huella", "password", "fingerprint"],
    ),
    page(
        "dateandtime",
        "Fecha y hora",
        "Date and time",
        &["reloj", "zona horaria", "clock", "time zone"],
    ),
    page(
        "regionlanguage",
        "Idioma y región",
        "Language and region",
        &["teclado", "keyboard layout"],
    ),
    page("gaming-gamemode", "Modo de juego", "Game mode", &[]),
    page(
        "easeofaccess-display",
        "Tamaño del texto",
        "Text size",
        &["letra grande", "accesibilidad", "accessibility"],
    ),
    page(
        "easeofaccess-highcontrast",
        "Temas de contraste",
        "Contrast themes",
        &[
            "alto contraste",
            "accesibilidad",
            "high contrast",
            "accessibility",
        ],
    ),
    page(
        "easeofaccess-narrator",
        "Narrador",
        "Narrator",
        &[
            "lector de pantalla",
            "accesibilidad",
            "screen reader",
            "accessibility",
        ],
    ),
    page(
        "easeofaccess-magnifier",
        "Lupa",
        "Magnifier",
        &["ampliar", "accesibilidad", "zoom", "accessibility"],
    ),
    page(
        "easeofaccess-keyboard",
        "Teclado en pantalla y teclas especiales",
        "On-screen keyboard and sticky keys",
        &["accesibilidad", "accessibility"],
    ),
    page(
        "privacy",
        "Privacidad y seguridad",
        "Privacy and security",
        &["permisos", "permissions"],
    ),
    page("privacy-location", "Ubicación", "Location", &["gps"]),
    page(
        "privacy-webcam",
        "Permisos de la cámara",
        "Camera permissions",
        &["webcam"],
    ),
    page(
        "privacy-microphone",
        "Permisos del micrófono",
        "Microphone permissions",
        &[],
    ),
    page(
        "windowsupdate",
        "Windows Update",
        "Windows Update",
        &["actualizaciones", "actualizar windows", "updates"],
    ),
    page(
        "windowsdefender",
        "Seguridad de Windows",
        "Windows Security",
        &["antivirus", "defender", "firewall"],
    ),
    page(
        "recovery",
        "Recuperación",
        "Recovery",
        &["restablecer el equipo", "reset this pc"],
    ),
    page(
        "troubleshoot",
        "Solucionar problemas",
        "Troubleshoot",
        &["reparar", "fix problems"],
    ),
];

const fn page(
    page: &'static str,
    spanish: &'static str,
    english: &'static str,
    keywords: &'static [&'static str],
) -> SettingsPage {
    SettingsPage {
        page,
        spanish,
        english,
        keywords,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_and_titles_are_unique() {
        for of in [
            |page: &SettingsPage| page.page,
            |page: &SettingsPage| page.spanish,
            |page: &SettingsPage| page.english,
        ] {
            let mut all: Vec<_> = SETTINGS.iter().map(of).collect();
            all.sort_unstable();
            let before = all.len();
            all.dedup();
            assert_eq!(all.len(), before);
        }
    }
}
