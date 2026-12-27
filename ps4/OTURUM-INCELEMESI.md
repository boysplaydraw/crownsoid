# Crownsoid PS4 v01.27 oturum incelemesi

27 Aralık 2026 · İncelenen başlangıç sürümü `8a5c104` (v01.26)

Birden fazla oyunun yalnız PS4'te açılamaması, PS4 istemcisinin ortak giriş ve yayın akışını incelemeyi öncelikli kılıyor. Aşağıdaki sorunlar kaynak kodda görüldü. Konsolun aldığı gerçek yanıt bilinmediği için hangisinin bildirilen kesintiye yol açtığı henüz doğrulanmadı. Testlerde gerçek hesaba giriş yapılmadı ve bulut oyun süresi kullanılmadı.

## Düzeltilen davranışlar

| Öncelik | Bulgular ve etkileri | v01.27 değişikliği |
| --- | --- | --- |
| Yüksek | Hesap yenilenirken ekran değiştirmek yeni anahtarın kaybolmasına neden olabiliyordu. Yayın sırasında yenilenen anahtar, oyun bitene kadar kaydedilmiyordu. | `console.rs` yenileme sırasında ekran geçişini bekletiyor. `play.rs` yenilenen bilgiyi ana iş parçacığına iletiyor. Eski profil yanıtları yeni ekrana uygulanmıyor. |
| Yüksek | PS4'te oyun ayrıntıları açıkken başka cihazda başlatılan oyun, PS4'teki başlatma işlemiyle kapatılabiliyordu. | `cloud.rs` içindeki `launch_action` değiştirme işleminden önce ekranda gösterilen oyun ve oturum kimliğini denetliyor. Değişiklik varsa işlem duruyor. |
| Yüksek | PS4 kullanıcısı belirlenemezse kayıt işlemi ortak bir kullanıcı numarasıyla ya da eski kullanıcı üzerinden devam edebiliyordu. | `platform.c` içindeki `storage` kullanıcı doğrulanamazsa okumayı ve yazmayı durduruyor. |
| Orta | Yeni oturuma ait yayın adresi henüz hazır değilken boş yanıt veya HTTP 404 doğrudan kapanış sayılıyordu. Son oynanan oyun bilgisi de etkin oyunla çelişebiliyordu. | Adres alınırken ilk 12 saniye boyunca geçici boş yanıtlar yeniden kontrol ediliyor. Açık bir kapanış durumu bekletilmiyor. Eski kayıt ancak kapanışı doğrulanırsa yok sayılıyor. |
| Orta | Ağ geçidi isteği gönderilemediğinde sunucu reddi ile yerel hata aynı görünüyordu. WebSocket son mesajı okunmadan bağlantı kapanabiliyordu. | `net_ps4.c` yerel hataya ayrı kod veriyor. `rtc.rs` önce tamponu okuyor ve kapanış kodunu gösteriyor. `play.rs` kurulum sırasında gelen durum isteklerini de yanıtlıyor. |
| Orta | İstek sınırı sonrası arka plan sorguları devam edebiliyordu. | HTTP 429 alındığında istemci hesap ve yayın isteklerine beş dakika ara veriyor. Süre uygulama belleğinde tutuluyor. Bu süre hizmetin kısıtlamasının ne zaman kalkacağını göstermez. |
| Orta | Çıkıştan kalan ayarlar hesap kaydı kabul edilerek kütüphane isteği başlatılıyordu. Bir tanılama satırındaki birden fazla Bearer değerinin yalnızca ilki gizleniyordu. | Oturum bilgisi yoksa QR ekranı açılıyor. Aynı satırdaki tekrarlanan Bearer değerleri de maskeleniyor. |

## Kalan kayıt riski

`client.rs` içindeki `Session::encoded` erişim ve yenileme bilgilerini JSON'a ekliyor. Sistem SaveData alanı kullanılamadığında `platform.c` içindeki `storage_file_rw` bu veriyi ek bir uygulama şifrelemesi olmadan yerel dosyaya yazabiliyor. Bir kayıt alanına başarıyla yazılması, diğer alandaki eski kopyayı geçersiz kılmıyor. Depolama alanı değişirse eski kayıt yeniden okunabilir. Konsolda hangi alanın kullanıldığı bilinmiyor.

v01.27 kullanıcı denetimini sıkılaştırıyor. Mevcut kayıtları silmiyor ve depolama biçimini değiştirmiyor. Kalıcı çözüm için güvenli depolama kullanılamadığında yalnız tercihleri saklamak ve oturum bilgisini bellekte tutmak değerlendirilmeli. Bu seçim bazı konsollarda her uygulama açılışında yeniden QR onayı gerektirebilir. Oturum dosyasını paylaşmayın.

## Yerel doğrulama

- PS4 kaynaklarının bilgisayarda çalışan 37 testi geçti. Konsol hedefi derlendi. `PkgTool.Core pkg_validate` 28 denetimin tamamını geçti. Bu testler PS4 sistem ağ ve kayıt servislerini gerçek donanımda çalıştırmıyor.
- Windows'ta 74 standart test ve ayrı çalıştırılan 7 entegrasyon testi geçti. DPAPI ve yerel WebRTC video aktarımı kısıtlı ortamda başarısız oldu, normal Windows kullanıcı ortamında geçti.
- Android'de 48 JUnit protokol testi ile çevrimdışı manifest ve yerel kitaplık denetimleri geçti. Linux paketlemesine ait 6 Python testi geçti. macOS ve iOS için derleme yapılmadı.
- Git dışında kalan eski `library.test.cjs` dosyası `legacy/library.js` bulunmadığı için çalışmadı. Bu dosyalar PS4 derlemesine dahil değil.
- Test paketi `target/ps4/Crownsoid-PS4-01.27.pkg` için SHA-256 değeri `08caaefe11451b57e77f4a7e6c17da625499cf1a56dc10fdc46724b02190c2c0`.

## Konsolda kontrol

1. Diğer cihazdaki oyunu kaydedin. Test için başka bir açık oyun olmadığından emin olun. PS4'te v01.27 sürümünü açın.
2. Kütüphane açılıyorsa mevcut girişle bir oyun deneyin. QR ekranı açılıyorsa bir kez onaylayın. Arka arkaya çıkış ve giriş yapmaya gerek yok.
3. Kesinti olursa ekrandaki hata satırını ve son aşamayı kaydedin. Ayarlar → Hata Bildir bölümündeki son olaylar da kullanılabilir. QR kodunu, profil bilgilerini, tam bağlantı adresini veya oturum dosyasını paylaşmayın.

| Gösterge | İstemcideki aşama |
| --- | --- |
| [1/5] | Mevcut oyunu doğrulama |
| [2/5] | Sıra ve yeni oyun başlatma |
| [3/5] | Oturuma ait yayın adresini alma |
| [4/5] | Kontrol bağlantısı ve WebSocket açılışı |
| [5/5] | WebRTC kurulumu, ağ yolu ve ilk kare |
| HTTP 401 veya 403 | İsteğin hangi aşamada reddedildiğini kaydedin. Tek başına hesap engelini kanıtlamaz. |
| HTTP 429 | İstemcinin beş dakikalık bekleme süresini tamamlayın. |
| WS 1008 | Karşı taraf kontrol kanalını ilke nedeniyle kapattı. Sayısal kod özel nedeni belirtmez. |
| Yerel kod -12, -13, -14, -15, -16 veya -17 | Sırasıyla bağlantı nesnesi oluşturma, istek oluşturma, başlık ekleme, gönderme, durum okuma veya gövde okuma aşaması. |

## v01.28 ile ICE zaman aşımı kontrolü

`[5/5] ICE zaman aşımı` görüldüğünde yayın sunucusu WebRTC teklifini yanıtlamış, ancak PS4 henüz doğrulanmış bir medya bağlantısı kuramamıştır. Ses çözücü bu aşamadan sonra başlatılır. STUN ve TURN değerleri sayaçtır. Tek başına sıfır değeri hesap engeli veya sunucu arızası göstermez.

v01.27 ilk uzak adresi aldıktan sonra en fazla dört kez daha adres sorguluyordu. v01.28, ilk adres çalışmadığında 25 saniyelik kontrol süresi boyunca yeni adresleri sorgulamaya devam eder. İstemci UDP paketlerini işlerken ağ geçidiyle adres alışverişini de sürdürür. Uygun alternatifler varsa yeni denemelerde diğer STUN ve TURN sunucularına geçer. PS4 istemcisi halen IPv4 ve UDP kullanır.

Yayın bağlantısı ilk deneme dahil en fazla üç kez denenir. Tekrar için aynı oyunun aynı oturumunun açık olduğu doğrulanmalıdır. Liste boş dönerse bir kez daha kontrol edilir. Hata ekranındaki deneme sayısı bu yüzden üçten küçük olabilir. Yeniden bağlantı döngüsü yeni oyun oluşturmaz ve uzak oyunu sonlandırma komutu göndermez.

Son hata ICE zaman aşımıysa sayaçlar Çarpı veya Daire ile kapatılana kadar ekranda kalır.

| Gösterge | Anlamı |
| --- | --- |
| Yerel / STUN | Toplam yerel bağlantı adayı ve bunlar içinde dış adresi STUN ile belirlenenlerin sayısı |
| TURN | Alınan aktarma adresi sayısı / o deneme için seçilen uygun UDP aktarma sunucusu sayısı |
| Uzak | Yayın sunucusundan alınan farklı kullanılabilir IPv4/UDP adres ve port çiftlerinin sayısı |
| UDP giden / Gelen | Soketin göndermeyi kabul ettiği ICE kontrol paketi sayısı ve bu aşamada okunan tüm UDP paketleri. Gelen paketlerin tümü geçerli ICE yanıtı olmayabilir. |
| Hata / Aday hatası | UDP kontrolü sırasında gönderme veya okuma hataları ve ağ geçidinde aday alışverişi sırasında oluşan hatalar |

Uzak sıfırsa önce adres alışverişine bakın. Uzak ve UDP giden sıfırdan büyük, Gelen sıfırsa farklı bir ağda tek bir karşılaştırma denemesi yapın. Aynı hata devam ederse yalnızca bu sayaçları ve sürüm numarasını paylaşın.

v01.28 için bilgisayarda 40 test ve 28 PKG denetimi geçti. Yeni testlerde 16. saniyeden sonra gelen uzak adres, yavaş istekler ve yeniden bağlanırken alternatif sunucu seçimi sınandı. Gerçek konsol bağlantısı henüz sınanmadı.

`target/ps4/Crownsoid-PS4-01.28.pkg` dosyasının SHA-256 değeri `42d643418e0fbe13529ae08ac7c5eb0284b7abe6845f81306e50cfa04e652fbf`.
