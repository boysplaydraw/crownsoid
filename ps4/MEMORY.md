# Crownsoid PS4 çalışma kaydı

20 Aralık 2026

- Hedef: PS4 sürümünün (`CRWN00001`, sürüm `01.10`) hiçbir PC yardımcısına (`PS4-Yayin.exe`) ihtiyaç duymadan PS4 üzerinde **tamamen bağımsız (standalone)** çalışması; `v01.03–v01.06` çökmeleri, `v01.07` aktif oturum / kalıcı HTTP / temiz çıkış düzeltmeleri ve `v01.10` hibrit arayüz yenilemesi.
- Mimari (`ps4/`):
  - Hesap ve oturum API'si (`https://cloud.boosteroid.com`): yerel `sceHttp` + `sceSsl` (`platform.c`, sistem TLS doğrulaması açık).
  - Gateway WebRTC sinyalleşmesi (`https://<gw>.boosteroid.com/webrtc/api/...`): `net_ps4.c` içinde thread-safe `gw_http_request` (yalnızca `*.boosteroid.com`, `cloud.boosteroid.com` hariç, hesap başlığı/çerez gönderilmez, `auto-redirect` kapalı).
  - Kontrol kanalı (`wss://<gw>/?...`): `sceNet` TCP + `mbedTLS 3.6.3` TLS 1.2/1.3 (`cacert-2025-12-02.pem` CA paketi, `MBEDTLS_SSL_VERIFY_REQUIRED` + SNI doğrulama) + RFC 6455 WebSocket (`ps4/rtc.rs`).
  - Medya aktarımı: `sceNet` bloklamayan UDP (`SCE_NET_SO_NBIO=0x1200`, 2 MB RCVBUF) + RFC 5389/8445 STUN/ICE (`ps4/rtc.rs`) + `mbedTLS 3.6.3` DTLS 1.2 + `MBEDTLS_SSL_DTLS_SRTP` (`SRTP_AES128_CM_HMAC_SHA1_80`, SHA-256 sertifika parmak izi doğrulamalı, `ps4/tls.c`) + RFC 3711 SRTP/SRTCP (ROC devri, şifreli PLI ve Receiver Report).
  - Medya çözücüler & dönüştürme (`ps4/codecs.cpp`, `ps4/videodec_ps4.c`, `ps4/media.c`):
    - **SSE2** hızlandırılmış BT.601 I420/NV12 -> RGB32 dönüştürme + birleşik doğrudan `1280x720 -> 1920x1080` ölçekleme (`SDL_BlitScaled` kaldırıldı, çift ön-tahsisli `1920x1080` tampon).
    - **PS4 donanım H.264 (`libSceVideodec2`)** + otomatik **OpenH264 2.6.0** yazılım yedeği (Hesap sekmesi `R2` ile `Otomatik (Donanım -> Yazılım)` / `Yazılım (CPU OpenH264)` seçimi).
    - **libopus 1.5.2** (48 kHz stereo `i16` PCM -> `SDL_QueueAudio`) + RTP sıra boşluğunda **FEC/PLC** paket kaybı telafisi.
  - Giriş & HUD (`ps4/hid_ps4.c`, `ps4/console.rs`, `ps4/play.rs`):
    - Fiziksel **USB Klavye** (`libSceKeyboard`) ve **USB Fare** (`libSceMouse`) desteği (tam basılı/bırakıldı VK takibi, fare tekerleği, menülerde gezinme).
    - İsteğe bağlı kompakt üst-sol **Performans HUD** (`HW/SW`, FPS, Mbps, paket kaybı % — `TOUCHPAD + OPTIONS` menüsünden açılıp kapanır ve kaydedilir).
  - Hesap sekmesi: PC IP / eşleştirme kodu kaldırıldı; Çözünürlük (`Kare`), Kare Hızı (`L2`), Bit Hızı (`Üçgen`), Video Çözücü (`R2`) ayarları eklendi.
- Eski PC yardımcısı dosyaları (`ps4/helper.rs`, `ps4/encode.c`, `ps4/wire.rs`, `ps4/secure.zig`, `PS4-Yayin.exe`) kaldırıldı.
- v01.04 Çökme Düzeltmeleri (`CE-34878-0`):
  1. **Hesap/Ayarlar sekmesinde D-pad çökmesi**: `change()` içinde `self.more = false` sıfırlanmıyordu ve D-pad Aşağı (`14`) `self.tab < 3` ile korunmuyordu; `self.load()` `self.ids[3]` indeks aşımıyla panic -> `abort()` yapıyordu. Düzeltildi ve Hesap sekmesine tam Yukarı/Aşağı/Sol/Sağ/Çarpı ayar navigasyonu (`setting_idx`) eklendi.
  2. **Oturum başlatmada `libSceVideodec2` çökmesi (`0xa0020101`)**: `videodec_ps4.c` artık `sceVideodec2QueryComputeMemoryInfo` + `sceVideodec2AllocateComputeQueue` + `resourceType=1` + `cpuAffinity=0x3f` + `cpuPriority=490` + `sceKernelMapNamedFlexibleMemory` + DirectMemory AU giriş tamponu + `clflush` + `sceGnmSubmitDone()` (`SceGnmDriver` linkli) kullanıyor; ayrıca varsayılan çözücü güvenli **Yazılım (`OpenH264 + SSE2`, `dec=1`)** yapıldı.
  3. **Oturum başlatmada thread stack taşması**: `play.rs` (`pkt` 64 KB, `opus_pcm`, `buf`), `rtc.rs` (`tmp` 8 KB/2 KB) ve `codecs.cpp` (`scratch` 7.6 KB) heap'e taşındı; `ps4-stream`/`ps4-decode` 2 MB, `crown-http` 512 KB yığınla (`SDL_CreateThreadWithStackSize`) açılıyor.
  4. **USB HID güvenliği**: `OrbisKeyboardData` (512 bayt union) ve `Ps4MouseData[8]` (512 bayt union, tam dizi adımı korunarak) firmware boyut farklarına karşı yığın taşmasına kapatıldı.
- v01.05 Oturum Başlatma Düzeltmeleri:
  1. **Thread oluşturma ve teşhis (`ps4/media.c`, `ps4/play.rs`, `ps4/console.rs`)**: `ps4-decode` ve `ps4-stream` artık `512 KB` yığınla (`crown-http` ile aynı kanıtlanmış değer) açılıyor; başarısız olursa `SDL_CreateThread` varsayılan yığınına düşüyor. `play_start` `-1/-2/-3` hata kodu döndürdüğünde ekranda tam kod gösteriliyor.
  2. **UI `job.thread` çakışması ve eksik başlıklar (`ps4/platform.c`, `ps4/play.rs`)**: `platform.c` içine thread-safe senkron `api_http_request` eklendi (`play.rs` artık UI'ın tek `job` yuvasına dokunmuyor). `worker` ve `api_http_request` isteklerine `Origin: https://cloud.boosteroid.com` ve `Device-Uniq-Id: ` başlıkları eklendi. `update_stream()` arka planda kalan UI isteğini temizce tüketiyor.
  3. **Esnek aktif oturum kontrolü (`ps4/cloud.rs`, `ps4/play.rs`)**: `current_raw` Android/Windows ile eşleştirildi (`ACTIVE=200 []` + `LIVE=403`, `ACTIVE=404` + `LIVE=404`, `ACTIVE=200 {"data":[]}` + `LIVE=200 {"error_code":...}` durumları `Ok(None)`). `appId==0` ise `/api/v1/streaming/session/details` üzerinden tamamlanıyor.
  4. **Gerçek zamanlı sıra WebSocket'i ve ayrıntılı hata mesajları (`ps4/play.rs`, `ps4/tls.c`)**: `enqueue` öncesi best-effort `/ws?uid=...&token=...` bağlantısı açılıp 150 ms döngüde dinleniyor (5 sn `ping`, 4 sn HTTP yedeği). API, gateway, TLS (`tls_last_error()`) ve DTLS hataları artık ekranda HTTP/durum kodlarıyla gösteriliyor.
- v01.06 `CE-34878-0` Oyun Başlatma Çökme Düzeltmeleri:
  1. **OpenH264 tek iş parçacığı düzeltmesi (`ps4/codecs.cpp`)**: `dec->Initialize(&param)` sonrasında `DECODER_OPTION_NUM_OF_THREADS` çağrısı `welsDecoderExt.cpp` içinde `delete[] m_pDecThrCtx` yapıp `pCtx == NULL` bırakıyordu; ayrıca çoklu iş parçacığı PS4'te `ksem_init`/`SCHED_FIFO` kullanıyordu. Kaldırıldı; OpenH264 artık güvenli tek iş parçacığında çalışıyor.
  2. **Eski SaveData `"dec": 0` migrasyonu (`ps4/client.rs`, `ps4/console.rs`, `ps4/media.c`, `ps4/play.rs`)**: v01.03'ten kalan `"dec": 0` değeri yazılım pencerede `libSceVideodec2` açmaya devam ediyordu. Ayar anahtarı `"hwdec"` olarak taşındı (varsayılan `0` = Yazılım OpenH264 + SSE2, `1` = Deneysel Donanım Videodec2).
  3. **Tembel çözücü başlatma ve güvenli `OrbisPadData` (`ps4/media.c`)**: Video çözücü ve çift `1920x1080` tamponları artık yalnızca ilk H.264 karesi geldiğinde açılıyor; `create_ps4_thread` `1 MB -> 512 KB -> varsayılan` yığın sırası deniyor; `OrbisPadData` 512 bayt `union` ile yığın korumalı.
  4. **Arka plan SaveData yalıtımı ve aşama mesajları (`ps4/platform.c`, `ps4/play.rs`)**: `storage()` `storage_guard` mutex ile korundu, arka plan `ps4-stream` içindeki `save()` çağrıları kaldırıldı (kayıt zaten `play::poll()` sonrası ana thread'de yapılıyor) ve ekrana `[1/5]`..`[5/5]` aşama bilgisi eklendi.
- v01.07 Video (`20261220_112757.mp4`) Düzeltmeleri:
  1. **Esnek aktif oturum doğrulaması (`ps4/cloud.rs`, `ps4/play.rs`)**: `ACTIVE`/`LIVE` kontrolleri `Launch.java` ile eşleştirildi; boş/null, `error_code` veya sarmalayıcısız `200` gövdeleri ve tek taraflı HTTP hataları artık yanlış `CHECK` üretmiyor; `queryString` içinden `sessionId` çıkarılıyor ve gerçek `CHECK` hatasında `(A:..., L:...)` kodları gösteriliyor.
  2. **Kalıcı tek UI HTTP worker & temiz çıkış (`ps4/platform.c`, `ps4/console.rs`, `ps4/build.py`)**: `begin_request` her istekte yeni thread açmak yerine tek kalıcı `crown-http` döngüsü (`worker_loop`) kullanıyor; çıkışta `sceSystemServiceLoadExec("exit", NULL)` (`SceSystemService`) ile `SDL_Quit` çökmesi önlendi.
  3. **Tembel/kalıcı ses aygıtı (`ps4/media.c`)**: `sound` ilk `media_audio()` çağrısında bir kez açılıp oturumlar arasında pause/clear ile yeniden kullanılıyor; `create_ps4_thread` `512 KB -> varsayılan` yığın kullanıyor.
- v01.10 Hibrit Arayüz Yenilemesi (`preview.png`, `settings.png`, `keyboard.png`, `Yayin-Paneli-Ornek.png`, `legacy/index.html`):
  1. **Yuvarlak 2D çizim araçları (`ps4/platform.c`)**: Alpha-blend destekli `rrect`, `rrect_border`, `circle_fill`, `crown_logo` ve `text_width` eklendi.
  2. **Performans HUD kartı (`ps4/media.c`)**: `Yayin-Paneli-Ornek.png` tarzında yarı saydam yuvarlak kart (çözünürlük/codec/HW-SW başlığı, büyük FPS/Mbps göstergeleri ve çubuklar, çözücü/paket kaybı/çözülen kare satırları).
  3. **5 sekmeli kenar çubuğu + 3 sütunlu kart grid + Türkçe klavye (`ps4/client.rs`, `ps4/console.rs`)**: `Library`, `My Library`, `Install`, `Yayın ayarları` (segmented FPS, bitrate slider, HUD toggle switch) ve `Hesap` (SaveData hata kodu ve `Üçgen` tekrar deneme korundu); `3x14` + `4` geniş tuşlu Türkçe sanal klavye; 5 adımlı `[1/5]`–`[5/5]` bağlantı çubuğu; yuvarlak oyun içi menü ve tuş başlığı alt bilgisi (`v01.10`).
- Doğrulama (host):
  - `21/21` host birim/E2E testi geçti (`bundled_ca_bundle_parses_cleanly`, `h264_open(4)`, `only_reuse_complete_start_response`, `saved_auth_is_not_url_decoded_twice`, `ice_discovery_and_peer_checks_are_separate`, `"dec":0 -> hwdec==0` migrasyonu, SSE2 I420/NV12 `1280x720 -> 1920x1080`, `ACTIVE`/`LIVE` esnek doğrulama, DTLS-SRTP, SRTP ROC, SRTCP PLI, libopus TOC/PLC).
  - `crownsoid.elf` dinamik sembol denetimi: `158` geçerli dinamik import (`sceSystemServiceLoadExec` dahil), beklenmeyen çözülmemiş sembol yok.
  - `PkgTool.Core pkg_validate`: tüm kontroller `[OK]` (`PS4.pkg` v01.10, 8323072 bayt, SHA-256 `dbd200a3e45883d20f5fec6339b88272743bfdc68cbc577c76283e77717622e2`).
  - Not: Gerçek PS4 donanımında v01.10 arayüz ve canlı Boosteroid yayını testi henüz yapılmadı (konsolda doğrulanmalıdır).
- Hesap bilgilerini, token'ları veya geçici yayın adreslerini bu dosyaya yazma.
