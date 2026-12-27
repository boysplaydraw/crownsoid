# Platformlar arası oturum incelemesi

27 Aralık 2026 · Git tabanı `8a5c104` · PS4 için yerel v01.27 değişiklikleri ayrıca incelendi.

## Çevrimdışı tekrarlanan davranışlar

Sahte yanıtlar yalnızca yerel test kodundan sağlandı. Hiçbir gerçek oyun başlatılmadı veya kapatılmadı. Aşağıdaki sonuçlar istemci davranışını gösteriyor. Hizmetin gerçek konsola hangi yanıtı gönderdiği bilinmiyor.

| Platform ve kod | Test koşulu | Gözlenen sonuç | Önerilen kabul ölçütü |
| --- | --- | --- | --- |
| Masaüstü · [launch.rs](src/launch.rs#L463) | Son oturum eski, ayrıntısı HTTP 410. Aynı oyun için etkin listede geçerli bir oturum mevcut. | İstemci son oturumun ayrıntısını aldı, etkin listeyi sorgulamadan “Boosteroid oyun oturumu isteğini reddetti” mesajını verdi. | Eski kayıt kapalıysa etkin listeye bakılmalı. Geçerli oturum varsa yeni sıraya girilmemeli. |
| Masaüstü · [launch.rs](src/launch.rs#L468) | Son oturum HTTP 404, etkin oturum listesi HTTP 500. | İstemci yeni sıra isteği gönderdi. | Hesabın durumu belirsizken yeni sıra isteği gönderilmemeli. |
| Android · [Launch.java](android/app/src/main/java/dev/crownsoid/Launch.java#L147) | Etkin liste HTTP 429, son oturum HTTP 204. | Kontrol, açık oyun yok sonucunu üretti. | İstek sınırı ekranda gösterilmeli ve başlatma durmalı. |
| Android · [Launch.java](android/app/src/main/java/dev/crownsoid/Launch.java#L186) | Normal başlatmada sunucuda farklı bir oyun var. Kullanıcının ekranda hangi oturumu gördüğü akışa aktarılmıyor. | Yerel sonlandırma denemesi bir kez çağrıldı. Açık oturum değiştirilirken eski bir uyarının yeterli sayılması mümkün. | Kullanıcının kapatmayı onayladığı oturum değişmişse durulmalı. Açıkça “devam et” seçimi zaten kimlik denetimi yapıyor. |
| Android · [Launch.java](android/app/src/main/java/dev/crownsoid/Launch.java#L169) | Etkin ve son oturum farklı kimlikler döndürüyor. | İstemci iki açık oturum uyarısıyla durdu. | Eski kaydın kapanışı doğrulanırsa etkin oyun kullanılmalı. Belirsizlik sürüyorsa iki oyuna da dokunulmamalı. |

Masaüstü denemeleri Windows'ta çalıştırıldı. Linux ve macOS aynı Rust akışını kullanıyor. Bu iki işletim sisteminde yerel çalıştırma yapılmadı.

## Kaynak incelemesinde görülen diğer sorunlar

1. **iOS çıkış ve yenileme.** [Çıkış](ios/Crownsoid/CrownsoidApp.swift#L121) kayıtları temizliyor. Daha önce başlamış [yenileme](ios/Crownsoid/BoosteroidAPI.swift#L508) döndüğünde hesabın hâlâ aynı olup olmadığını denetlemeden yeni bilgiyi kaydediyor. Eski oturum geri gelebilir.
2. **iOS kapanış doğrulaması.** [endSession](ios/Crownsoid/LaunchManager.swift#L287) sorgu hatasıyla açık oturum bulunmamasını aynı sonuca bağlıyor. [Etkin oturum seçimi](ios/Crownsoid/LaunchManager.swift#L213) birden fazla kayıtta ilkini alıyor. Kapanış doğrulanmadan yeni sıraya geçilebilir.
3. **iOS sıra yönetimi.** [Başlatma döngüsü](ios/Crownsoid/LaunchManager.swift#L330) başarısız başlatma yanıtı sonrasında aynı sıra anahtarını tekrar kullanabiliyor. İptalde sıradan ayrılma isteği bulunmuyor.
4. **Linux çıkış ve güncelleme.** [Yerel kayıt kodu](src/vault.rs#L474) anahtarlık silme hatasını yok sayıyor. Anahtarlık yeniden erişilebilir olduğunda eski oturum görünebilir. Ayrıca `9726d20` ile alternatif dosya kaydında kullanıcı adı yerine sayısal kullanıcı kimliğine geçildi. Eski dosyaları taşıyan bir adım görünmüyor. Güncellemeden sonra yalnızca bu kayıt yolunu kullananlar yeniden giriş yapmak zorunda kalabilir.

## Önceki düzeltmelerin kapsamı

`9726d20` adres ve başlık doğrulama, WebSocket çerçeve sınırları, kayıt yönetimi ve dağıtım iş akışlarında somut değişiklikler içeriyor. Masaüstü ve Android’in oyun başlatma akışı bu değişiklikte düzenlenmedi. iOS başlatma kodundaki değişiklik ağ geçidi seçimiyle sınırlı. Sonraki `e114ecb` ve `a3c5693` iOS derleme düzeltmeleri içeriyor. Git geçmişi kullanılan modeli doğrulamıyor.

Masaüstünün ilgili 14 mevcut testi ve PS4'ün Opus ses çözme ve WebSocket tamponu testleri geçti. Ek denemeler gözlenen davranışı kaydetti. Bunlar düzeltmenin uygulandığını göstermez. iOS için bu ortamda derleme veya cihaz testi yapılmadı. Bu incelemede uygulama kaynakları ve paketleri değiştirilmedi.
