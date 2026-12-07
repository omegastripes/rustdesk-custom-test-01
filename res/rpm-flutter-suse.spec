Name:       findesk
Version:    1.5.3
Release:    0
Summary:    RPM package
License:    GPL-3.0
URL:        https://findesk.finrosa.ru
Vendor:     findesk <info@findesk.finrosa.ru>
Requires:   gtk3 libxcb1 libXfixes3 alsa-utils libXtst6 libva2 gstreamer-plugins-base gstreamer-plugin-pipewire
Recommends: libayatana-appindicator3-1 xdotool
Provides:   libdesktop_drop_plugin.so()(64bit), libdesktop_multi_window_plugin.so()(64bit), libfile_selector_linux_plugin.so()(64bit), libflutter_custom_cursor_plugin.so()(64bit), libflutter_linux_gtk.so()(64bit), libscreen_retriever_plugin.so()(64bit), libtray_manager_plugin.so()(64bit), liburl_launcher_linux_plugin.so()(64bit), libwindow_manager_plugin.so()(64bit), libwindow_size_plugin.so()(64bit), libtexture_rgba_renderer_plugin.so()(64bit)

# https://docs.fedoraproject.org/en-US/packaging-guidelines/Scriptlets/

%description
The best open-source remote desktop client software, written in Rust.

%prep
# we have no source, so nothing here

%build
# we have no source, so nothing here

# %global __python %{__python3}

%install

mkdir -p "%{buildroot}/usr/share/findesk" && cp -r ${HBB}/flutter/build/linux/x64/release/bundle/* -t "%{buildroot}/usr/share/findesk"
mkdir -p "%{buildroot}/usr/bin"
install -Dm 644 $HBB/res/findesk.service -t "%{buildroot}/usr/share/findesk/files"
install -Dm 644 $HBB/res/findesk.desktop -t "%{buildroot}/usr/share/findesk/files"
install -Dm 644 $HBB/res/findesk-link.desktop -t "%{buildroot}/usr/share/findesk/files"
install -Dm 644 $HBB/res/128x128@2x.png "%{buildroot}/usr/share/icons/hicolor/256x256/apps/findesk.png"
install -Dm 644 $HBB/res/scalable.svg "%{buildroot}/usr/share/icons/hicolor/scalable/apps/findesk.svg"

%files
/usr/share/findesk/*
/usr/share/findesk/files/findesk.service
/usr/share/icons/hicolor/256x256/apps/findesk.png
/usr/share/icons/hicolor/scalable/apps/findesk.svg
/usr/share/findesk/files/findesk.desktop
/usr/share/findesk/files/findesk-link.desktop

%changelog
# let's skip this for now

%pre
# can do something for centos7
case "$1" in
  1)
    # for install
  ;;
  2)
    # for upgrade
    systemctl stop findesk || true
  ;;
esac

%post
cp /usr/share/findesk/files/findesk.service /etc/systemd/system/findesk.service
cp /usr/share/findesk/files/findesk.desktop /usr/share/applications/
cp /usr/share/findesk/files/findesk-link.desktop /usr/share/applications/
ln -sf /usr/share/findesk/findesk /usr/bin/findesk
systemctl daemon-reload
systemctl enable findesk
systemctl start findesk
update-desktop-database

%preun
case "$1" in
  0)
    # for uninstall
    systemctl stop findesk || true
    systemctl disable findesk || true
    rm /etc/systemd/system/findesk.service || true
  ;;
  1)
    # for upgrade
  ;;
esac

%postun
case "$1" in
  0)
    # for uninstall
    rm /usr/bin/findesk || true
    rmdir /usr/lib/findesk || true
    rmdir /usr/local/findesk || true
    rmdir /usr/share/findesk || true
    rm /usr/share/applications/findesk.desktop || true
    rm /usr/share/applications/findesk-link.desktop || true
    update-desktop-database
  ;;
  1)
    # for upgrade
    rmdir /usr/lib/findesk || true
    rmdir /usr/local/findesk || true
  ;;
esac
