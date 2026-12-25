# Crownsoid

MIT lisanslı, **açık kaynaklı (open-source)** çok platformlu yerel Boosteroid bulut oyun istemcisi (**Windows x64**, **macOS**, **Android / Android TV**, **Linux** ve **PS4 standalone**). Sürüm notları ve tüm değişiklikler için [Değişiklik Günlüğü (CHANGELOG.md)](CHANGELOG.md) dosyasına bakın. Windows x64 sürümü için `Crownsoid-Setup-0.1.19.exe` kurulum paketini veya `crownsoid.exe` dosyasını açın. Kütüphane ve ayarlar yerel arayüzde çalışır. Windows’ta tarayıcı yalnızca kullanıcı “Tarayıcıda giriş yap” seçeneğini seçtiğinde açılır. Oyun yayını uygulamanın içinde kalır.

## Kullanım

- Yön tuşları, D-pad veya sol çubuk ile gezinin. Enter veya A ile seçin. Esc, B veya sağ tık ile menüye dönün. F11 tam ekranı değiştirir. Gamepad simgesi ve ipuçları yalnızca bağlı bir kontrolcü algılandığında görünür.
- Kütüphanede **Sırala** ve **Filtre** için kaydırılabilir seçim menüleri ile **Favoriler (`★`)** desteği yer alır. 4 sekmeli Ayarlar (Yayın, Arayüz, Hata Bildir, Hakkında), GitHub otomatik güncelleme ve canlı değişiklik günlüğü dahildir.
- Yayın tercihleri Windows’ta `%APPDATA%/Crownsoid/settings.txt` dosyasına kaydedilir.

## Yayın ayarları

Kare hızı için 30, 60, 90 veya 120 FPS seçin. Bağlantı hızı ve hedef bit hızı aynı değerdir. Tek kaydırıcı 1–100 Mbps aralığında çalışır ve başlangıç değeri 25 Mbps’dir. Kaydırıcıyı sürükleyin, üzerinde fare tekerleğini çevirin veya odaklandığında sol ve sağ yön tuşlarını kullanın. Gamepad için D-pad ve sol çubuk desteklenir.

Windows x64 tarafında çözünürlük ve kare hızı istekleri yayın ağ geçidine iletilir. FPS ve bit hızı üst sınırları sunucuya bildirilir. Hizmetin kabul edeceği değerler pakete ve sunucuya bağlıdır.

### Performans göstergesi

Yayın ayarlarında Performans göstergesi açıksa ilk oyun karesiyle birlikte seçilen köşede panel görünür. İlk kurulumda açıktır; var olan tercih korunur. Yayın sırasında **Windows’ta `F3` / `Start+L1`**, **Android’de `Start+L1` / `F3` / üst çubuk `FPS` düğmesi**, **PS4’te `OPTIONS+L1`** ile panel `Kapalı → Ayrıntılı → Tek satır` arasında canlı olarak değiştirilir. Uygulama menüsünde `F3` kayıtlı ayarı değiştirir. Menüdeki küçük göstergede arayüzün hızı ve hedef Mbps yer alır.

Yayın panelinde çözünürlük ve codec, çözülen görüntüden alınır. Sayaç ilk görüntüden itibaren geçen süreyi gösterir. Ölçümler yaklaşık saniyede bir yenilenir. İlk örnek gelene kadar alanlarda -- görünür.

- FPS çözülen video karelerini, Mbps alınan video RTP trafiğini gösterir. İki grafik son 30 ölçümü saklar.
- Gelen / çizilen satırı birleştirilen karelerle çizim için yüklenen yeni karelerin saniyedeki sayısını gösterir. Aynı görüntünün tekrar çizilmesi bu sayıya eklenmez.
- İşleme ort. / P95 satırı bir kareyi çözme ve ekrana uygun renklere dönüştürmenin toplam süresini gösterir. P95, örneklerin yüzde 95’inin aşmadığı süredir. Çözme / renk satırı iki aşamanın ortalama sürelerini ayrı verir.
- Giriş RTT, klavye veya fare olayının gönderilmesi ile eşleşen sunucu yanıtının WebSocket üzerinden alınması arasındaki süredir. Güncel yanıt yoksa -- görünür. Jitter, istemcinin RTP paketlerini okuduğu andaki zamanlama değişkenliğinin tahminidir. İstemci yükünden etkilenebilir.
- Paket kaybı, video sıra numaralarından son ölçüm aralığı için tahmin edilir. Atlanan kare, çizilmeden önce daha yeni bir kareyle değiştirilen görüntülerin oturum toplamıdır.

Windows'ta H.265 veya AV1 seçildiğinde istemci yerel desteği denetler ve tercih edilen codec'i H.264 seçeneğiyle birlikte sunar. Sunucu yalnızca H.264 bildirirse H.264 kullanılır. Otomatik ve GPU seçenekleri önce NVIDIA NVDEC'i FFmpeg CUVID üzerinden dener. Donanım çözücüsü açılamazsa veya art arda çözme hataları olursa istemci CPU'ya döner. CPU seçimi doğrudan yazılım çözücüsünü açar. Performans paneli alınan görüntünün codec'ini ve kullanılan çözücüyü gösterir.

## İlk giriş ve oturum

Kayıtlı oturum varsa doğrudan Library açılır. İlk girişte Hesap ekranında iki yöntemden birini seçin.

- **QR koduyla giriş yap** düğmesine basıp kodu telefonunuzla tarayın ve Boosteroid’de onaylayın.
- **Tarayıcıda giriş yap** düğmesi bilgisayarınızın varsayılan tarayıcısında Boosteroid’in onay bağlantısını açar. Gerekirse e-posta, şifre ve ikinci doğrulama adımlarını Boosteroid’de tamamlayıp Crownsoid’e dönün. Crownsoid şifrenizi almaz.

İki yöntem aynı beş dakikalık onay isteğini kullanır. QR ekrandayken de tarayıcıya geçebilirsiniz. Tarayıcı açılamazsa aynı QR kodunu kullanabilirsiniz. Onay servisi çalışmıyorsa iki yöntem de etkilenebilir. İptal et düğmesi uygulamanın onayı beklemesini durdurur. Adresin cloud.boosteroid.com olduğunu kontrol edin. Yalnızca kendi başlattığınız isteği onaylayın. Kodu ve onay bağlantısını paylaşmayın.

Hesap ekranındaki “Oturum bu cihaza kaydedildi” mesajı, oturum bilgisinin geri okunabildiğini belirtir. Sol alttaki Çıkış düğmesi uygulamayı kapatır ve kayıtlı oturumu korur. Hesap menüsündeki Oturumu kapat cihazdaki kaydı ve bellekteki listeleri siler. Sunucudaki diğer oturumlar etkilenmez. Boosteroid yenileme yetkisini iptal ederse veya güvenli kayıt yapılamazsa yeniden giriş gerekebilir.

Windows sürümü kullanıcı kapsamındaki DPAPI ile şifrelenmiş veriyi %LOCALAPPDATA%/Crownsoid/boosteroid.dpapi konumunda tutar. Bu dosyayı başka kullanıcılarla paylaşmayın. Linux kodu secret-tool ve çalışan bir Secret Service, macOS kodu Keychain kullanır. Güvenli depo hatasında ekranda uyarı gösterilir. Düz metin yedek oluşturulmaz.

## Boosteroid listeleri

- Library, Boosteroid’in Library koleksiyonunu gösterir.
- My Library, hesaba eklenen oyunları getirir.
- Install, yalnızca Install & Play koleksiyonunu getirir. Koleksiyon bulunamazsa hata gösterilir. Genel katalog bu listeye eklenmez.

Oturum açıldığında üç liste sırayla alınır. My Library açık oturumda normal şartlarda her dakika, ayrıca 15 saniyeden uzun bir aradan sonra sekmeye dönüldüğünde eşitlenir. Library ve Install için ilk sayfa otomatik güncellenir. Liste sonuna yaklaşırken sonraki bölümler yüklenir. Birden fazla bölüm yüklendiyse Şimdi yenile ilk sayfadan yeniden başlar. Oyun sayısının yanındaki + işareti daha fazla sayfa olduğunu gösterir. Önceki ve Sonraki düğmelerini veya fare tekerleğini kullanın.

Kütüphane isteği 401 döndürürse kayıtlı yenileme bilgisiyle bir kez yeniden denenir. Sunucu 403 döndürürse otomatik tekrar durur. Sunucu 429 döndürürse beş dakika beklenir. Sorun bildirirken yalnızca HTTP hata satırını paylaşın.

## Oyun bilgileri ve yayın

Library, My Library veya Install listesinden bir oyun seçin. Kartı fare, Enter veya gamepad A ile açabilirsiniz. Mağaza, tür, yayıncı ve açıklama Boosteroid verilerinde bulunduğu ölçüde gösterilir. Kimlik yoksa oyun başlatma düğmesi gösterilmez. Esc, B veya sağ tık listeye döner.

### Windows x64 üzerinde oyun açma

1. Boosteroid oturumunuzla Library, My Library veya Install sekmesinden oyunu seçin. Aynı adlı oyunlar için mağaza bilgisini kontrol edin.
2. İsteğe bağlı Bağlantıyı denetle düğmesi yerel WebRTC teklifini, seçili çözücüyle örnek video karesini ve hesap üzerinden ağ geçidi listesini sınar. Makine ayırmaz ve uçtan uca oynatmayı doğrulamaz.
3. Yayını başlat mevcut Boosteroid oturumunu kullanır. Aynı oyunun etkin oturumu bulunduğunda ona bağlanmayı dener. Diğer durumlarda seçtiğiniz oyun kimliğiyle Boosteroid sırasına girer. Bu işlem hesabınızda gerçek bir bulut oyun oturumu açabilir ve kullanım sürenizi etkileyebilir. Abonelik, oyun lisansı ve mağaza girişleri geçerlidir.
4. Sırada İptal et veya Esc ile çıkabilirsiniz. İstemci kendi başlattığı sıradan ayrılma isteğini gönderir. Sunucu oturum oluşturmayı tamamlamışsa iptal düğmesi uzak makineyi kapatmayabilir.
5. Yayında **F10** veya gamepad üzerinde **Back + Start** oturum menüsünü açar. Yön tuşlarıyla seçin ve Enter veya A ile onaylayın. Esc veya B oyuna döner. **F11** tam ekranı, **F3** / **Start+L1** 3 kademeli performans göstergesini, **L3+R3** gamepad fare modunu, **F12** ekran görüntüsü almayı tetikler.
6. **Yayından ayrıl** yerel bağlantıyı keser. Boosteroid oturumu açık tuttuğu sürece geri dönebilirsiniz. **Oturumu sonlandır** onaydan sonra uzak oyunun kapatılmasını ister. Önce oyunu kaydedin. Sunucudan kapanış doğrulanamazsa uyarı gösterilir ve devam kaydı korunur.

Windows, son oyun ve oturum kimliğini kullanıcıya özel DPAPI korumasıyla `%LOCALAPPDATA%\Crownsoid\resume.dpapi` içinde saklar. Hesaptan çıkınca bu kayıt silinir. Uygulamayı yeniden açtığınızda aynı oyunda **Devam et / Başlat** seçeneğini kullanın. İstemci canlı oturumları ve gerekirse kayıtlı kimliği sunucudan kontrol eder. Boosteroid oturumu kapatmışsa yeni oturum başlatılabilir.

### Yerel kütüphaneler

Canlı oynatma ve ayrıntı ekranındaki test Windows x64 için medya desteği etkin [libdatachannel](https://libdatachannel.org/pages/reference.html) ile FFmpeg 8 paylaşımlı kütüphanelerini kullanır. datachannel.dll, avcodec-62.dll, avutil-60.dll, swscale-9.dll ve bunların bağımlılıkları gerekir. Önce EXE klasörü, ardından varsa C:\Program Files\obs-studio\bin\64bit kontrol edilir. OBS çalıştırılmaz. Bu DLL dosyaları pakete dahil değildir. Katalog ve QR girişi bu bileşenleri gerektirmez.

### Kapsam ve doğrulama

Crownsoid hesap ve katalog için curl, yayın API'si ve WebSocket için Windows WinHTTP, medya için yerel WebRTC ve FFmpeg kullanır. Tarayıcıyla girişte yalnızca Boosteroid’in tek kullanımlık onay bağlantısı açılır. Uygulamada kayıtlı erişim ve yenileme anahtarları tarayıcıya aktarılmaz. Eski web profilleri okunmaz veya silinmez. Sorun bildirirken yalnızca ekrandaki hata metnini ve sayısal kodları paylaşın. Oturum kimliğinizi, erişim belirtecinizi veya bağlantı sorgunuzu paylaşmayın.

Windows x64, macOS (`12.0+`, `arm64` / `x64`), Linux (`x64` / `arm64`, `glibc >= 2.35`), Android / Android TV ve PS4 standalone sürümlerinin tümü yerel WebRTC oyun yayınını destekler. macOS DMG paketleri medya destekli `libdatachannel.dylib` ve minimal LGPL FFmpeg 7.1 (`H.264`, `H.265`, `AV1/dav1d`, `Opus`) kütüphanelerini doğrudan `Contents/Frameworks/` içine gömülü olarak içerir; ayrıca Homebrew kurulumu gerekmez. Linux tarafında `libdatachannel.so` ve FFmpeg (`libavcodec.so`, `libavutil.so`, `libswscale.so` — FFmpeg 4.4–8) ile OpenSSL (`libssl.so.3` / `libssl.so.1.1`) çalışma zamanında `dlopen` ile yüklenir; ikili dosya bu kütüphanelere statik/DT_NEEDED olarak bağlanmaz. Hesap ekranında giriş yapan kullanıcının profil bilgileri ve abonelik durumu gösterilir. Boosteroid sunucu MS gecikme testi Ayarlar üzerinden çalıştırılabilir.

Protokol referansı olarak [OpenStroid](https://github.com/OpenCloudGaming/OpenStroid) kaynak kodu incelendi ve oturum/giriş akışı Rust’a uyarlandı; OpenStroid çalıştırılmaz.

## Kaynaktan derleme

Windows x64 için Python 3 ile python fetch_raylib.py çalıştırın. Rust GNU hedefiyle cargo test --target x86_64-pc-windows-gnu ve cargo build --release --target x86_64-pc-windows-gnu kullanın. Bu çalışma alanında paketlenmiş yerel araçlarla build-local.cmd kullanılabilir.

Linux için asgari hedef **Ubuntu 22.04 LTS (x86_64 ve ARM64)**. GitHub Actions, Ubuntu 22.04, 24.04 ve 26.04 üzerinde birim testlerini, derlemeyi ve sanal ekranda pencere açılışını kontrol edecek şekilde yapılandırıldı. Linux sürümü yerel WebRTC oyun yayını, kapak görselleri, oturum devam ettirme ve tarayıcıyla giriş özelliklerini içerir. [AppImage, Flatpak, DEB ve RPM derleme adımları](linux/README.md).

Linux ve macOS için raylib 5.5 paylaşımlı kütüphanesini sisteminize kurun. Bağlayıcının raylib dizinini bulduğundan emin olun. Özel dizinlerde RUSTFLAGS="-L native=/dizin/lib" kullanın. Ardından cargo test ve cargo build --release çalıştırın. Linux ve macOS üzerinde oyun bilgileri kodu mevcuttur. Bu platformlar doğrulanmadı.

Lisanslar [LICENSE](LICENSE), [assets/OFL.txt](assets/OFL.txt), [assets/raylib-LICENSE](assets/raylib-LICENSE) ve [assets/qrcodegen-LICENSE](assets/qrcodegen-LICENSE) dosyalarındadır.

## Android telefon ve Android TV

[Android derleme ve cihaz kontrolleri](android/README.md) ayrı bir Android projesinde yer alıyor. Windows’ta `Android-Derle.cmd` dosyası Android 9 ve üzeri telefonlar ile Android TV için `Android.apk` oluşturur. Android arayüzü Java, tuş eşlemesi Rust, ses ve görüntü aktarımı WebRTC kullanır. Fiziksel ve sanal gamepad, `L3+R3` / `Start+R3` fare modu, `#@!` sembol katmanlı sanal klavye, 3 kademeli canlı performans paneli (`Start+L1` / `F3` / `FPS`), canlı GitHub değişiklik günlüğü ve uygulama içi APK güncelleme dahildir.

## PlayStation 4 (Standalone)

`PS4.pkg` (`CRWN00001`), PC yardımcısı gerektirmeyen %100 bağımsız bir PS4 istemcisidir. Tüm TLS, DTLS-SRTP ve medya çözümleme işlemleri konsol üzerinde çalışır.

- **Yayın motoru**: PS4 Yerel WebRTC, varsayılan Videodec2 donanım / OpenH264 çözücüsü ve Opus ses (FEC/PLC).
- **Kontroller**: DualShock 4 ve USB klavye/fare desteği, `OPTIONS` basılı Oturum Menüsü, `OPTIONS+L1` 3 kademeli performans paneli, `L3+R3` fare modu (L1/L2/Circle sağ tık, R1/R2/Cross sol tık, sağ analog / D-pad scroll) ve `#@!` sembol katmanlı sanal klavye.
- **Kararlılık ve veri**: Asenkron oyun kapak görselleri, güvenilir oturum sonlandırma ve oyun değiştirme akışı, sol analog kayması (stick drift) koruması (`Menüde sol analog` anahtarı ve 4 seviyeli ölü bölge) ile SaveData + GoldHEN yedeği.
- **Güncelleme ve derleme**: Hakkında sekmesinde canlı GitHub değişiklik günlüğü ve QR sürüm bağlantısı yer alır. Kaynaktan derlemek için `python ps4/build.py` komutunu çalıştırın.
