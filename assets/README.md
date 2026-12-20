# Periphery logo kit

## Files

| Folder | What | Use it for |
|---|---|---|
| `app/periphery-app.ico` | App icon, 16–256 px in one file | The .exe icon, installer, Start menu, Settings window |
| `app/periphery-app-*.png` | App icon PNGs, 16–1024 px | Store listing, website, GitHub, social |
| `tray-ico/` | Four tray icons, 16–48 px each | The notification-area icon (see below) |
| `tray-png/` | The same tray icons as separate PNGs | If your framework wants PNGs instead of .ico |
| `lockup/` | Icon + "Periphery" wordmark, dark and light | Website header, README banner, slides |
| `svg/` | Editable vector masters for everything | Future edits, new sizes |

Sizes 16–32 px of the app icon use a simplified flat version of the scene, because the detailed laptop drawing turns into a smudge that small. 48 px and up use the full illustration.

## Tray icon: which file when

| Taskbar theme | Periphery on | Periphery off |
|---|---|---|
| Dark | `periphery-tray-on-dark-taskbar.ico` | `periphery-tray-off-dark-taskbar.ico` |
| Light | `periphery-tray-on-light-taskbar.ico` | `periphery-tray-off-light-taskbar.ico` |

Windows does not swap tray icons for you. Read the taskbar theme (not the app theme) from the registry:

```
HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize
  SystemUsesLightTheme  (DWORD)  1 = light taskbar, 0 = dark taskbar
```

`AppsUseLightTheme` is a different setting (app windows), and the two can differ, so use `SystemUsesLightTheme` for the tray.

To follow live changes, listen for `WM_SETTINGCHANGE` with `lParam` pointing to the string `"ImmersiveColorSet"`, re-read the value and call `Shell_NotifyIcon(NIM_MODIFY, ...)` with the matching icon.

Minimal C# (WinForms `NotifyIcon`) sketch:

```csharp
static bool TaskbarIsLight() =>
    (int)(Microsoft.Win32.Registry.GetValue(
        @"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "SystemUsesLightTheme", 0) ?? 0) == 1;

void UpdateTrayIcon(bool enabled)
{
    var theme = TaskbarIsLight() ? "light" : "dark";
    var state = enabled ? "on" : "off";
    trayIcon.Icon = new Icon($"periphery-tray-{state}-{theme}-taskbar.ico", SystemInformation.SmallIconSize);
}

// re-run UpdateTrayIcon when SystemEvents.UserPreferenceChanged fires
// with e.Category == UserPreferenceCategory.General
```

Loading the .ico with `SystemInformation.SmallIconSize` makes Windows pick the hand-tuned 16/20/24/32 px frame that matches the display scaling, instead of shrinking a bigger one.

## Colours

| Role | Hex |
|---|---|
| Accent (lit edge) | `#4C8DFF` |
| Background | `#111113` / `#1B1B1F` |
| Tray glyph, dark taskbar | `#8E8E98` pad, `#F4F4F6` finger |
| Tray glyph, light taskbar | `#8A8A94` pad, `#1B1B1F` finger |

Wordmark typeface: Inter Display SemiBold, converted to outlines in the lockup files, so no font install is needed.
