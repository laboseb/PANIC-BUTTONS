PANIC — Emergency shutdown and restart for Windows 10 / 11
==========================================================
© S.BAILLEUL + AI Claude Opus 5 — version 1.6.1 (English / français)
Licence: GNU GPL v3 or later (LICENSE.txt) — source: github.com/laboseb/PANIC-BUTTONS

PANIC.exe is standalone: no installation, no dependency, no administrator
rights. Put it anywhere (Desktop, USB key…) and run it. 64-bit, about
1.6 MB (the four voice announcements are built in). Written in Rust; also
installs cleanly with PANIC-1.6.1-setup.exe.

The full illustrated guide is PANIC-User-Guide.pdf (Start menu > PANIC),
and the built-in help opens with a right-click > "Help…".


THE THREE BUTTONS
-----------------
· SHUTDOWN (red, yellow base) — immediate forced power-off, the equivalent
  of  shutdown /s /f /t 0 : everything is closed by force.
· RESTART THE PC (blue, steel base) — full restart, the equivalent of
  shutdown /r /f /t 0. It finishes Windows updates already installed.
· SECURITY (green) — the equivalent of Ctrl+Alt+Del: lock the session,
  Task Manager, switch user, sign out, Windows Services (services.msc),
  Sleep and Hibernate (greyed out if Windows does not allow them; neither
  finishes pending updates — the blue button does).

Unsaved data is lost with red and blue — that is the principle. Hence the
protections: a safety cover to lift, or a safety glass to break, before
the second click fires the action; a cancellable countdown closes the
protection again.


WHY IT MATTERS
--------------
Many people do not keep an eye on their Windows updates and do not apply
them: security fixes wait for weeks, and the whole system — personal or
professional — stays exposed to vulnerabilities already fixed. PANIC shows
how long the PC has gone without a real restart, puts an orange badge on
the blue button when updates are waiting, and guides the user in two
steps: 1) install them from Windows Update, 2) restart to finish them.
After 5 days without a restart (adjustable), it recommends a maintenance
restart. "Check Windows updates" (right-click) opens the Windows Update
status window, in a simple or an expert view, with "Copy diagnostic".


LANGUAGE
--------
PANIC speaks English or French: buttons, menus, windows, tooltips,
notifications and built-in help. In Settings, below the sections, two
flags: "Français" and "English". One click switches the window at once;
OK applies it to the whole of PANIC. Until a flag is chosen, PANIC follows
the Windows language (French if Windows is in French, English otherwise).
The voice announcements are recorded in French.
Policy: Language (0 Windows language, 1 French, 2 English);
command line: PANIC.exe --config lang=en


COMMAND LINE
------------
PANIC.exe              starts according to the saved settings
PANIC.exe --now        immediate shutdown, whatever the settings
PANIC.exe --reboot     immediate restart (finishes installed updates)
PANIC.exe --settings   opens the interface and the settings
PANIC.exe --config key=value [key=value ...]   writes settings, no interface
PANIC.exe --show-config   shows the effective configuration
PANIC.exe --help       help (text in a console, window otherwise)
PANIC.exe --log        diagnostic log in %TEMP%\PANIC.log

Settings are stored in HKEY_CURRENT_USER\Software\PanicButton; group
policies go under HKLM (or HKCU)\SOFTWARE\Policies\PanicButton — see the
user guide, "Enterprise deployment", and the ENTREPRISE folder.

PANIC talks to no server: all checks are local.
