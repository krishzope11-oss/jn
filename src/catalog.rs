//! Searchable list of Windows settings pages and classic tools.
//! Each line: Title | target | extra search words
pub struct Setting { pub title: &'static str, pub target: &'static str, pub words: &'static str, pub group: &'static str }

const RAW: &[(&str, &str)] = &[
("System", "Display|ms-settings:display|screen resolution scale monitor brightness hdr refresh rate
Night light|ms-settings:nightlight|blue light warm eyes
Graphics|ms-settings:display-advancedgraphics|gpu performance game
Sound|ms-settings:sound|audio volume speaker microphone output input
Volume mixer|ms-settings:apps-volume|app sound level
Notifications|ms-settings:notifications|alerts banners quiet
Focus|ms-settings:quiethours|do not disturb concentration
Power and battery|ms-settings:powersleep|sleep screen off energy timeout
Battery saver|ms-settings:batterysaver|charge laptop
Storage|ms-settings:storagesense|disk space full clean cleanup
Storage Sense rules|ms-settings:storagepolicies|automatic cleanup temp
Multitasking|ms-settings:multitasking|snap windows alt tab desktops
Clipboard|ms-settings:clipboard|copy paste history
Remote Desktop|ms-settings:remotedesktop|rdp connect
About this PC|ms-settings:about|specs ram processor device name rename version
For developers|ms-settings:developers|developer mode terminal"),
("Network and devices", "Wi-Fi|ms-settings:network-wifi|wifi wireless internet password
Network status|ms-settings:network-status|internet connection
Ethernet|ms-settings:network-ethernet|cable lan ip address dns
VPN|ms-settings:network-vpn|private tunnel
Mobile hotspot|ms-settings:network-mobilehotspot|share internet tether
Airplane mode|ms-settings:network-airplanemode|flight radio
Proxy|ms-settings:network-proxy|server
Advanced network settings|ms-settings:network-advancedsettings|adapter reset sharing
Bluetooth and devices|ms-settings:bluetooth|pair headphones wireless
Printers and scanners|ms-settings:printers|print scan
Mouse|ms-settings:mousetouchpad|pointer speed scroll cursor
Touchpad|ms-settings:devices-touchpad|gestures tap scroll
Typing|ms-settings:typing|keyboard autocorrect suggestions
Pen and Windows Ink|ms-settings:pen|stylus
AutoPlay|ms-settings:autoplay|usb drive insert
USB|ms-settings:usb|connect
Phone Link|ms-settings:mobile-devices|android iphone mobile"),
("Personalisation", "Background|ms-settings:personalization-background|wallpaper desktop picture
Colours|ms-settings:colors|colors dark mode light accent transparency
Themes|ms-settings:themes|look desktop icons cursor
Lock screen|ms-settings:lockscreen|picture sign in screensaver
Start menu|ms-settings:personalization-start|pinned recommended layout
Taskbar|ms-settings:taskbar|icons alignment hide widgets tray
Fonts|ms-settings:fonts|typeface install"),
("Apps", "Installed apps|ms-settings:appsfeatures|uninstall remove program modify
Default apps|ms-settings:defaultapps|browser open with file type association
Startup apps|ms-settings:startupapps|boot slow login launch
Optional features|ms-settings:optionalfeatures|add feature windows
Apps for websites|ms-settings:appsforwebsites|links open
Video playback|ms-settings:videoplayback|hdr streaming"),
("Accounts", "Your info|ms-settings:yourinfo|picture profile microsoft account
Sign-in options|ms-settings:signinoptions|password pin fingerprint face hello
Email and accounts|ms-settings:emailandaccounts|mail
Other users|ms-settings:otherusers|family add account
Work or school|ms-settings:workplace|domain organisation
Windows backup|ms-settings:backup|sync onedrive"),
("Time and language", "Date and time|ms-settings:dateandtime|clock timezone
Language and region|ms-settings:regionlanguage|keyboard layout country format
Speech|ms-settings:speech|voice microphone"),
("Gaming", "Game Bar|ms-settings:gaming-gamebar|xbox overlay
Captures|ms-settings:gaming-gamedvr|record screen clip
Game Mode|ms-settings:gaming-gamemode|performance fps"),
("Accessibility", "Text size|ms-settings:easeofaccess-display|bigger font larger
Visual effects|ms-settings:easeofaccess-visualeffects|animation scrollbars transparency
Mouse pointer|ms-settings:easeofaccess-mousepointer|cursor size colour
Magnifier|ms-settings:easeofaccess-magnifier|zoom
Colour filters|ms-settings:easeofaccess-colorfilter|color blind greyscale
Contrast themes|ms-settings:easeofaccess-highcontrast|high contrast
Narrator|ms-settings:easeofaccess-narrator|screen reader
Captions|ms-settings:easeofaccess-closedcaptioning|subtitles
Keyboard accessibility|ms-settings:easeofaccess-keyboard|sticky keys on-screen"),
("Privacy and security", "Windows Security|ms-settings:windowsdefender|antivirus defender virus firewall
Device encryption|ms-settings:deviceencryption|bitlocker
General privacy|ms-settings:privacy-general|ads tracking advertising
Location|ms-settings:privacy-location|gps
Camera access|ms-settings:privacy-webcam|webcam permission
Microphone access|ms-settings:privacy-microphone|mic permission
Diagnostics and feedback|ms-settings:privacy-feedback|telemetry data
Activity history|ms-settings:privacy-activityhistory|timeline
Searching Windows|ms-settings:cortana-windowssearch|index search files
Find my device|ms-settings:findmydevice|lost"),
("Update and recovery", "Windows Update|ms-settings:windowsupdate|patch upgrade check
Update history|ms-settings:windowsupdate-history|uninstall update
Advanced update options|ms-settings:windowsupdate-options|pause active hours drivers
Troubleshoot|ms-settings:troubleshoot|fix problem repair
Recovery|ms-settings:recovery|reset pc reinstall
Activation|ms-settings:activation|licence license product key"),
("Classic tools", "Control Panel|control.exe|old settings
Task Manager|taskmgr.exe|processes cpu memory kill frozen slow
Device Manager|devmgmt.msc|drivers hardware
Disk Management|diskmgmt.msc|partition format drive letter
Services|services.msc|background service
Event Viewer|eventvwr.msc|errors log crash
Task Scheduler|taskschd.msc|automatic job
Programs and Features|appwiz.cpl|uninstall
Network adapters|ncpa.cpl|network connections dns ip
System properties|sysdm.cpl|environment variables performance visual effects
Power plans|powercfg.cpl|high performance battery
Mouse properties|main.cpl|pointer double click
Sound devices|mmsys.cpl|playback recording
Internet options|inetcpl.cpl|proxy certificates
Firewall rules|wf.msc|port block allow
Disk Cleanup|cleanmgr.exe|space temp junk
Defragment and optimise|dfrgui.exe|trim ssd drive speed
Resource Monitor|resmon.exe|disk cpu network usage
System information|msinfo32.exe|hardware specs bios
Startup configuration|msconfig.exe|boot safe mode
Character map|charmap.exe|symbols"),
];

pub fn all() -> Vec<Setting> {
    RAW.iter().flat_map(|(group, block)| block.lines().map(move |l| {
        let mut p = l.split('|');
        Setting { title: p.next().unwrap(), target: p.next().unwrap_or(""), words: p.next().unwrap_or(""), group }
    })).collect()
}

/// Every typed word must match the title, group or search words. Titles win.
pub fn score(s: &Setting, query: &str) -> Option<i32> {
    let (title, words, group) = (s.title.to_lowercase(), s.words.to_lowercase(), s.group.to_lowercase());
    let mut total = 0;
    for t in query.to_lowercase().split_whitespace() {
        total += if title.starts_with(t) { 100 }
            else if title.split([' ', '-']).any(|w| w.starts_with(t)) { 80 }
            else if words.split(' ').any(|w| w.starts_with(t)) { 50 }
            else if title.contains(t) { 40 }
            else if group.contains(t) { 20 }
            else { return None };
    }
    Some(total)
}

pub fn open(s: &Setting) -> Result<(), String> {
    if !cfg!(windows) { return Err("Windows settings can only be opened on Windows".into()); }
    let r = if s.target.starts_with("ms-settings:") { open::that_detached(s.target) }
        else { open::that_detached(crate::tweaks::sys::system32().join(s.target)) };
    r.map_err(|e| format!("Couldn't open {}: {e}", s.title))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn top(q: &str) -> &'static str {
        let mut v: Vec<_> = all().into_iter().filter_map(|s| score(&s, q).map(|n| (-n, s.title))).collect();
        v.sort_by_key(|x| x.0);
        v[0].1
    }
    #[test]
    fn catalogue_is_well_formed() {
        let v = all();
        let mut t: Vec<_> = v.iter().map(|s| s.target).collect();
        t.sort();
        t.dedup();
        assert_eq!(t.len(), v.len());
        assert!(v.iter().all(|s| s.target.starts_with("ms-settings:") || s.target.contains('.')));
    }
    #[test]
    fn everyday_words_work() {
        assert_eq!(top("wallpaper"), "Background");
        assert_eq!(top("resolution"), "Display");
        assert_eq!(top("dark mode"), "Colours");
        assert_eq!(top("kill frozen"), "Task Manager");
        assert_eq!(top("wifi password"), "Wi-Fi");
    }
}
