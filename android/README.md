# Crownsoid Android ve Android TV

Bu proje Android 9 (API 28) ve üzeri telefonlar ile Android TV için tek bir APK hedefler. Yerel Android arayüzü Java, klavye ve gamepad tuş eşlemesi Rust, görüntü ve ses aktarımı WebRTC kullanır. WebView veya harici tarayıcıda oyun açma kodu yoktur.

## Derleme

Windows’ta klasörü açın ve kök dizindeki **Android-Derle.cmd** dosyasını çalıştırın. Betik JDK 17, Android 35 platformu, Build Tools 35.0.0 ve Gradle 8.9 arar. Eksik araçları proje içindeki `.tools/android` klasörüne veya tanımlı Android SDK dizinine indirir. SDK lisanslarını okuyup kabul etmeniz istenebilir. İlk derlemede Maven Central ve Google Maven bağlantısı gerekir.

Birim testleri, APK imza kontrolü ve yerel kitaplık kontrolleri başarılı olursa kök dizinde **Android.apk** oluşur. Bu kişisel kullanım için debug imzalı pakettir. Güncellemelerde oturumun korunması için aynı imzalama anahtarıyla derleyin. Farklı GitHub Actions çalıştırmaları farklı debug anahtarı üretebilir.

JDK 17, SDK ve Gradle 8.9 kuruluysa kök dizinden aşağıdaki komutu da çalıştırabilirsiniz.

```sh
gradle -p android :app:testDebugUnitTest :app:assembleDebug
```

Bu komutun çıktısı `android/app/build/outputs/apk/debug/app-debug.apk` dosyasıdır. GitHub Actions kullananlar için elle başlatılan `Android phone and TV` iş akışı da bulunur.

## Kontroller

- İlk girişte QR kodunu başka bir cihazla tarayın, **E-posta ve şifre ile giriş** seçeneğini kullanın veya **Tarayıcıda giriş yap** düğmesini seçin. Bu seçenekler aynı beş dakikalık Boosteroid onay isteğini kullanır. Hesap doğrulaması yenilenemediğinde Crownsoid tekrar giriş seçeneği sunar.
- Oturum bilgileri Android Keystore anahtarıyla şifrelenir. Ayarlar üzerinden çıkış yapabilirsiniz.
- TV kumandasında yön tuşları odağı taşır. OK seçer. Gamepad sol çubuk ve A ile menüleri kontrol edebilir. Geri veya B önceki sayfaya döner.
- Library, My Library ve Install sekmelerinde seçili liste açılışta ve ön planda her dakika eşitlenir. Install sekmesi Install & Play koleksiyonunu ister. Oyun ayrıntılarından başlatma isteği gönderilir. Sunucu seçimi otomatiktir.
- Yayında **Geri**, **Menü** veya **F10** oturum menüsünü açar. **Yayından ayrıl** yalnızca yerel bağlantıyı keser. **Oturumu sonlandır** onaydan sonra Boosteroid üzerindeki oyunun kapatılmasını ister. Önce oyunu kaydedin. Açık oturum algılanırsa kütüphanedeki devam düğmesinin yanından da sonlandırma isteği gönderebilirsiniz. F3 performans panelini değiştirir.
- Fiziksel giriş aygıtı bulunmadığında sanal gamepad açılır. Ekrana dokunarak kontrolleri çağırabilir, üst çubuktan klavye veya fareye geçebilirsiniz.
- Bağlantı ekranı ICE durumunu, sunucu sayısını ve gönderilen ve alınan bağlantı adaylarını gösterir. **Yeniden bağlan** aynı oturumun yayın adresini yeniler. İlk tekrar denemesinde cihazın desteklediği H.264 ve Opus biçimleri tercih edilir. Hizmet kullanılabilir bir TURN sunucusu verdiyse bağlantı onun üzerinden denenir.
- Boosteroid kullanılabilir ICE sunucusu sağlamazsa Google STUN yedeği otomatik devreye girer. Bu durumda Google STUN sunucusu IP adresinizi görür.
- Oyun değiştirirken Crownsoid önce mevcut oturumun kontrol bağlantısından kapatma isteği gönderir. Kapanış doğrulanamazsa ikinci oyun sıraya alınmaz. Geçici bir bağlantı hatasında **Devam et** bilgisi korunur. Oyun değişiminden önce oyununuzu kaydedin ve kayıtların eşitlenmesini bekleyin.
- Çözünürlük, FPS, bitrate ve codec birer istektir. Gerçek değerler abonelik, sunucu ve cihazın WebRTC çözücülerine bağlıdır. H.265 ve AV1 her cihazda kullanılamayabilir. Paneldeki RTT ağ gidiş dönüş süresini gösterir. Decode değeri alınan video karelerinin aralıktaki ortalama çözme süresidir.

## Doğrulama

`python android/verify.py` başlatıcıları, TV görsellerini ve dört mimarinin ELF başlıklarıyla JNI işlevlerini denetler. Rust 1.85.0 ve Python ile `python android/native/build.py` komutu giriş kitaplıklarını yeniden üretir. NDK içindeki ld.lld PATH üzerindeyse standart bağlayıcıyı kullanır. Bağlayıcı yoksa yalnızca dış bağımlılık ve yeniden konumlandırma içermeyen iki Rust işlevi için sınırlı ELF üretimi yapılır. GitHub iş akışı NDK bağlayıcısını kullanır.

Cihaz doğrulamasında hem telefon hem TV ana ekranından açılma, dokunmadan tüm menülerde gezinme, QR girişi, yeniden açılışta oturum, oyun listeleri, sıradan çıkış, gerçek yayın, ses, giriş aygıtı takıp çıkarma ve panel değerleri kontrol edilmelidir.

Windows derlemesi, JUnit testlerini `:app:verifyDebugProtocol` göreviyle ayrı bir Java sürecinde çalıştırır. Türkçe karakter içeren proje yollarında kaynaklar geçici bir dizinde derlenir. Android 9 alt sınırı, telefon ve TV başlatıcıları, imza ve yerel kitaplıklar paket üzerinde kontrol edildi. Fiziksel cihaz testleri bekliyor.
