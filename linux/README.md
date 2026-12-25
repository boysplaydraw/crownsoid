# Linux paketleri

Crownsoid için Linux masaüstü hedefi Ubuntu 22.04 LTS ve üzeri, x86_64 ve ARM64 (aarch64). ARM64 hedefi 64 bit Linux kullanıcı alanı gerektirir. 32 bit ARM ve Android APK bu paketler kapsamında değildir.

Linux kaynaklarında yerel arayüz, hesap ve profil/abonelik bilgileri, kütüphane, kapak görselleri, tarayıcıyla giriş (`xdg-open`), oturum devam ettirme (`secret-tool`), oyun başlatma, WebRTC aktarımı ve yayın performans paneli yer alır. Canlı oyun yayını için sistemde veya uygulama yanında `libdatachannel.so` (medya destekli), FFmpeg 4.4–8 (`libavcodec`, `libavutil`, `libswscale`) ve WSS sinyalleşmesi için OpenSSL (`libssl.so.3` veya `libssl.so.1.1`) paylaşımlı kütüphanelerinin bulunması gerekir; bu kütüphaneler çalışma zamanında `dlopen` ile yüklendiği için `glibc <= 2.35` uyumluluğu korunur.

## Dosya seçimi

Mimariyi öğrenmek için `uname -m` çalıştırın. İki mimari için aynı dosya dağıtılmaz.

| Çıktı | x86_64 | aarch64 |
|---|---|---|
| AppImage | Crownsoid-x64.AppImage | Crownsoid-arm64.AppImage |
| Flatpak | Crownsoid-x64.flatpak | Crownsoid-arm64.flatpak |
| DEB | Crownsoid-x64.deb | Crownsoid-arm64.deb |
| RPM | Crownsoid-x64.rpm | Crownsoid-arm64.rpm |

Öncelikli hedefler AppImage ve Flatpak. Ubuntu, Mint, Debian, Pop!_OS ve Zorin OS için DEB, Fedora ve openSUSE için RPM de üretilir. SteamOS, Bazzite, Arch, Manjaro, EndeavourOS ve CachyOS için ilk tercih Flatpak. Bu dağıtımlar ve belirli ARM cihazları üzerinde uyumluluk henüz doğrulanmadı.

## Derleme

GitHub Actions içindeki **Linux packages** iş akışı elle başlatılır. GitHub’da yayın veya sürüm oluşturmaz. 22.04 çalıştırıcılarında yerel uygulama ve raylib 5.5 aynı mimaride derlenir. 26.04 çalıştırıcıları bu çıktıları kullanarak Flatpak paketini hazırlar. `input-*` ara dosyaları kurulum paketi değildir.

Yerel derlemede kaynak ağacının kökünde, hedef cihazla aynı mimaride Ubuntu 22.04 ve güncel kararlı Rust kullanın. Önce aşağıdaki araçları kurun.

```sh
sudo apt-get update
sudo apt-get install -y python3 build-essential binutils cmake git curl libsecret-tools patchelf pkg-config rpm desktop-file-utils squashfs-tools file xvfb xauth libgl1-mesa-dri libasound2-dev libx11-dev libxrandr-dev libxi-dev libgl-dev libglu1-mesa-dev libxcursor-dev libxinerama-dev libxkbcommon-dev libwayland-dev libwayland-bin wayland-protocols
python3 -B -m unittest discover -s linux
python3 linux/package.py native
```

Çıktı dizini `target/linux/`. Derleme raylib kaynağını, AppImage oluşturma aracını ve çalışma zamanını GitHub’dan alır. Rust bağımlılıkları proje içindedir. AppImage, DEB ve RPM için glibc 2.35 üstündeki sembol gereksinimleri reddedilir. X11 ve Wayland derleme seçenekleri açıktır. Sanal ekran kontrolü X11 kullanır.

Flatpak aşaması için Flatpak 1.16 veya üzeri ile Freedesktop SDK ve Platform 25.08 gerekir. Ayrı makine kullanılıyorsa aynı mimariye ait `target/linux/input-x64` veya `target/linux/input-arm64` klasörünü proje içinde aynı konuma kopyalayın.

```sh
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.freedesktop.Sdk//25.08 org.freedesktop.Platform//25.08
python3 linux/package.py flatpak
```

## Kullanım ve test

AppImage dosyasına çalıştırma izni verip açın. Flatpak için örneğin `flatpak install --user --bundle target/linux/Crownsoid-arm64.flatpak` ve ardından `flatpak run dev.crownsoid.Crownsoid` komutlarını kullanın. Flatpak, ağ, grafik, ses ve giriş aygıtı erişimi ister. Gamepad için Flatpak 1.16 ve üzerini tercih edin. Dosya sisteminin tamamına erişim verilmez.

AppImage, DEB ve RPM sürümlerinde hesap için curl, kalıcı oturum için secret-tool ile bir Secret Service gerekir. Flatpak çalışma zamanı eksik yardımcı araçları paket içinden kullanır. Güvenli depolama kullanılamadığında düz metin parola veya oturum kaydı oluşturulmaz.

Her iki mimaride uygulama açılışı, X11 ve Wayland, QR girişi, yeniden açılışta oturum, üç kütüphane sekmesi, klavye, fare ve gamepad fiziksel cihazda ayrıca doğrulanmalıdır. Windows geliştirme ortamında Linux paketleri henüz üretilemedi.
