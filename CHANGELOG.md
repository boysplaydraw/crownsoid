# Değişiklik Günlüğü (Changelog)

Bu dosya Crownsoid'in tüm sürümlerindeki önemli değişiklikleri özetler. PS4, Android ve Windows istemcileri ayrıca **Ayarlar → Hakkında** bölümünde ve yeni güncelleme bildirimi ekranında doğrudan GitHub Releases üzerinden canlı değişiklik günlüğünü gösterir.

## v0.1.21-android.20 (2026-12-28)
- Kütüphanedeki **Güncelle** düğmesi artık **Hakkında** sekmesindeki **İndir ve kur** düğmesine gider. İndirme yüzdesi ve hata mesajları aynı kartta görünür.
- Kurulum için önce Android paket yükleyicisi çağrılır. Güncelleme bildirimi kütüphane eşitlemesini yeniden başlatmaz.
- İlk 50 oyun hazır olduğunda liste açılır. Kalan oyunlar arka planda yüklenir.
- Dar ekranlarda ayar sekmeleri tek satırda kaydırılabilir. Oyun detayları yüklenince kütüphanedeki kapak korunur ve mağaza adı tekrarlanmaz.

## v0.1.21 (2026-12-26)
- **Linux gömülü medya bağımlılıkları**: Tüm Linux paketleri (`AppImage`, `.deb`, `.rpm`, `.flatpak`) artık `libdatachannel v0.25.0` ve minimal LGPL **FFmpeg 7.1.1** (statik `dav1d 1.5.1`: `h264`, `hevc`, `opus`, `libdav1d`, `mjpeg`, `webp`, `png`, `bmp`, `gif`) kütüphanelerini `$ORIGIN` RPATH ile doğrudan paket içinde barındırır; hem canlı yayın hem kapak görselleri ek kurulum olmadan çalışır.
- **Linux şifreli yerel oturum kasası yedeği**: `secret-tool` bulunmayan/çalışmayan ortamlarda (ör. KDE Plasma) oturum ve devam kaydı `$XDG_CONFIG_HOME/Crownsoid/` altında `0600` izinli, SHA-256 CTR + HMAC-SHA-256 ile şifreli yerel kasaya kaydedilir.
- **Sürüm senkronu ve AppImage yeniden başlatma**: Masaüstü sürümü artık `Cargo.toml` (`CARGO_PKG_VERSION`) ile senkron tutulur ve AppImage güncellemesi indirildikten sonra tek tıkla **"Yeniden başlat"** desteklenir.
- **Masaüstü arayüz düzeltmeleri**: Ekran bazlı çakışmasız durum/hata mesajı yerleşimi, üst performans çubuğunun (`y=10`) başlık/kart üstüne binmesinin giderilmesi ve `™`/`®` gibi font karakterlerinin eklenmesi.
- **PS4 `v01.25`**: ICE zaman aşımı, çıkış sonrası temiz oturum sıfırlama ve Videodec2/Gnm senkronu, SDL ses thread güvenliği, `frame_buf` kilidi ve SRTP sınır kontrolleriyle `CE-34878-0` çökme düzeltmeleri (`CRWN00001`).

## v0.1.20 (2026-12-26)
- **Abonelik planı ve geçerlilik/yenileme tarihi düzeltmesi (tüm platformlar)**: Boosteroid web istemcisinin gerçek üretim uç noktaları (`/api/v1/user` ve `/api/v1/payments/subscriptions/active` → `/api/v1/payments/subscriptions`) ile alan adları (`billingPlan`, `billingTariff`, `statusCode`, `nextPaymentDatetime`, `canceledDatetime`) eklendi; abonelik bilgisi erken kesilmeden plan adı ve tarih tamamlanana kadar sorgulanır (**Windows**, **macOS**, **Linux**, **Android** ve **PS4**).
- **macOS gömülü canlı yayın bağımlılıkları**: `Crownsoid-macos-arm64.dmg` ve `Crownsoid-macos-x64.dmg` artık `libdatachannel.dylib` v0.25.0 ve minimal LGPL **FFmpeg 7.1.1** (`H.264`, `H.265`, `AV1/dav1d`, `Opus`, `libswresample`) kütüphanelerini doğrudan paket içinde barındırır; Homebrew veya ek kurulum gerekmez.
- **PS4 `v01.23`**: Üstüne kurarak güncelleme (`APP_VER`/`VERSION` artışı) ve gerçek abonelik/geçerlilik tarihi desteği (`CRWN00001`).
- Tüm platform sürümleri `v0.1.20` olarak hizalandı: Windows (`Crownsoid-Setup-0.1.20.exe`), macOS (`arm64` / `x64`), Linux (`x64` / `arm64`), Android (`0.1.20-android.17`) ve PS4 PKG (`v01.23`).

## v0.1.19 (2026-12-25)
- Linux yerel WebRTC oyun yayını (`x64` ve `arm64`): `dlopen`/`dlsym` ile çalışma zamanında yüklenen OpenSSL (`libssl.so.3` / `libssl.so.1.1`), `libdatachannel.so` ve FFmpeg 4.4–8 (`libavcodec`, `libavutil`, `libswscale`) desteği eklendi; `glibc <= 2.35` uyumluluğu ve sıfır ek `DT_NEEDED` bağımlılığı korundu.
- Linux kapak görselleri (Raylib bellek içi çözücü), `secret-tool` üzerinden `boosteroid-resume` oturum devam ettirme ve `xdg-open` ile tarayıcıyla giriş (Flatpak `curl` uyumlu).
- macOS yerel WebRTC oyun yayını: `Security.framework` TLS WebSocket istemcisi, `libdatachannel.dylib`, FFmpeg 7/8 ve Keychain oturum devam ettirme (`BoosteroidResume`).
- Hesap ekranında profil bilgileri ve abonelik durumu kartı (**Windows**, **macOS**, **Linux**, **Android** ve **PS4**); Linux/macOS kapak görseli çözücü düzeltmesi (ImageIO/CoreGraphics + FFmpeg/WebP) ve `impl Drop for Socket`, `decode_cover`, yinelenen oyun satırı çizimi düzeltmeleri.
- Tüm platform sürümleri `v0.1.19` olarak hizalandı: Windows (`Crownsoid-Setup-0.1.19.exe`), macOS (`arm64` / `x64`), Linux (`x64` / `arm64`), Android (`0.1.19-android.16`) ve PS4 PKG (`v01.21`).

## v0.1.18 (2026-12-22)
- Gerçek mağaza algılama (Windows/Linux, Android, PS4): Boosteroid API yanıtlarındaki `store`, `stores`, `launcher`, `platform`, `distribution`, `provider`, `drm`, `client`, `vendor`, `marketplace` alanları ile ikon/etiket ve başlık/slug geri dönüşü taranarak gerçek mağazalar (`Steam`, `Epic Games`, `Rockstar Games Launcher`, `Ubisoft Connect`, `EA App`, `Xbox`, `Battle.net`, `Wargaming`, `Riot Games`, `GOG`, `Standalone`) otomatik algılanır. Desteklenmeyen veya kütüphanede oyunu olmayan mağazalar listeye eklenmez.
- Tek ve çoklu mağaza filtresi: tüm platformlarda aynı anda birden fazla mağaza seçilip filtrelenebilir (ör. `Steam` + `Rockstar Games Launcher`), çoklu mağaza oyunları her mağazasında ayrı ayrı sayılır ve filtrelenir.
- Android ve PS4 üzerinde onay kutulu çoklu seçim modalı (`Temizle` / `Uygula`); Windows/Linux üzerinde `✓` onay kutulu ve tıklanabilir `Uygula` düğmeli çoklu seçim modalı.
- Güncel `README.md` temizliği ve tüm platform sürümlerinin `v0.1.18` olarak hizalanması (PS4 PKG `v01.20`, Android `0.1.18-android.15`, Windows/Linux `0.1.18`).

## v0.1.17 (2026-12-22)
- Canlı Değişiklik Günlüğü: PS4, Android ve Windows istemcileri GitHub Releases notlarını doğrudan uygulama içinde (yeni güncelleme kartında ve Hakkında sekmesinde) otomatik gösterir; çevrimdışı modda yerleşik özet kullanılır.
- Depo genelinde `CHANGELOG.md` eklendi ve `README.md` bağlantısı güncellendi.
- PS4 oturum sonlandırma düzeltmesi (`v01.19`): `terminating` sinyali soket kapanmadan önce gönderilir, hayalet aktif oturumlar `/session/details` ile doğrulanır ve kapanış sırasında canlı "OTURUM KAPATILIYOR" ekranı gösterilir.
- PS4 oyun değiştirme düzeltmesi: GTA 4 gibi bir oyundan başka bir oyuna geçişte otomatik oturum değiştirme çalışır; L2 ile devam seçeneği ise yine tam oturum eşleşmesini korur.
- PS4 sol analog kayması (stick drift) koruması: oyun içi menü ve sanal klavyede yalnızca D-pad aktif; ana menü için "Menüde sol analog" anahtarı ve 4. ölü bölge seviyesi (Çok Geniş 34) eklendi.
- Tüm platform sürümleri `v0.1.17` olarak hizalandı (PS4 PKG `v01.19`, Android `0.1.17-android.14`, Windows/Linux `0.1.17`).

## v0.1.16 (2026-12-21)
- Canlı oyun içi performans paneli geçişi: PS4 (`OPTIONS+L1`), Android (`Start+L1`, `F3`, üst çubuk `FPS` düğmesi) ve Windows (`F3`, `Start+L1`) üzerinde `Kapalı → Ayrıntılı → Tek satır` döngüsü.
- Geliştirilmiş sanal klavye (PS4 ve Android): `#@!` sembol katmanı, 40 ms tuş basılı tutma ve 20 ms aralık ile güvenilir metin girişi.
- Geliştirilmiş Gamepad Fare modu: `L3+R3` / `Start+R3` geçişi, sol analog kuadratik eğri, `Cross/A/R1/R2` sol tık, `Circle/B/L1/L2` sağ tık ve sağ analog / D-pad kaydırma.
- PS4 asenkron oyun kapak görselleri (yetki başlığı göndermeyen önbellek), güvenilir Oturum Menüsü (`OPTIONS` basılı tutma) ve varsayılan donanım Videodec2 çözücüsü.
- PS4 oturum kaydında GoldHEN SaveData yedeği eklendi.

## v0.1.15 (2026-12-21)
- Sırala ve Mağaza filtresi için kaydırılabilir seçim menüleri.
- Favori oyunlar (`★`), Boosteroid HDR (10-bit) ve uzak klavye dili (`EN-US` / `TR-Q` / `DE`) desteği.
- Tek satır performans göstergesi (HUD), analog ölü bölge ayarları ve oyun içi titreşim (rumble).
- Çapraz platform tanılama araçları, maskelenmiş günlükler ve Android pil optimizasyonu kontrolü.

## v0.1.14 (2026-12-21)
- 4 sekmeli Ayarlar arayüzü (Yayın, Arayüz, Hata Bildir, Hakkında) ve GitHub issue bildirim kısayolları.
- Boosteroid sunucu MS gecikme testi ve aktif TURN + Google STUN yedeği.
- GitHub otomatik güncelleme desteği: Windows kurulum sihirbazı, Android APK, Linux AppImage ve PS4 QR yönlendirmesi.

## v0.1.13 (2026-12-20)
- Birleşik Obsidian/Mint arayüzü, kenarlıklı oyun kartları ve kapak desteği.
- Windows, Android / Android TV, Linux ve PS4 için temel çok platformlu paketleme iyileştirmeleri.
