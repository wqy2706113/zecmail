// Android-only copy. The signed app reports its own capabilities in mining.init.
// The browser demo never imports this file or talks to the native service.
window.ZMiningPhone = (() => {
  'use strict';
  const locales = ['en', 'zh-CN', 'ko', 'fr', 'ja', 'it', 'de'];
  const strings = {
    androidInfo: [
      'Light mode · 256 MiB cache plus working memory. You can stop mining from the Android notification.',
      '轻量模式 · 256 MiB 缓存及额外工作内存。可在安卓通知栏停止挖矿。',
      '경량 모드 · 캐시 256 MiB와 작업 메모리. Android 알림에서 채굴을 중지할 수 있습니다.',
      'Mode léger · Cache de 256 Mio et mémoire de travail. Arrêtez le minage depuis la notification Android.',
      '軽量モード · 256 MiB のキャッシュと作業用メモリ。Android 通知から採掘を停止できます。',
      'Modalità leggera · Cache di 256 MiB e memoria di lavoro. Puoi interrompere il mining dalla notifica Android.',
      'Leichter Modus · 256 MiB Cache plus Arbeitsspeicher. Mining lässt sich über die Android-Benachrichtigung stoppen.'
    ],
    privacy: [
      'Locking the wallet stops mining. Turning the screen off leaves it running. Android may interrupt a session.',
      '锁定钱包会停止挖矿。关闭屏幕仍会继续，安卓系统也可能中断运行。',
      '지갑을 잠그면 채굴이 중지됩니다. 화면을 꺼도 계속됩니다. Android가 중지할 수 있습니다.',
      'Verrouiller le portefeuille arrête le minage. Éteindre l’écran le laisse actif. Android peut interrompre la session.',
      'ウォレットをロックすると停止します。画面を消しても続きますが、Android が停止することがあります。',
      'Bloccare il portafoglio arresta il mining. A schermo spento continua. Android può interrompere la sessione.',
      'Das Sperren der Wallet beendet das Mining. Bei ausgeschaltetem Display läuft es weiter. Android kann es unterbrechen.'
    ],
    disclosure: [
      'This phone will use CPU power in the background, even with the screen locked or a low battery. It can heat up and drain the battery. The pool sees your IP, payout address and worker name. Stop from the Android notification or lock the wallet.',
      '挖矿会持续使用手机 CPU，即使切到后台、锁屏或电量低也会继续。手机可能发热，电池可能耗尽。矿池会看到你的 IP、收款地址和矿工名。可从安卓通知栏停止，或锁定钱包。',
      '백그라운드, 화면 잠금, 배터리 부족 상태에서도 CPU를 사용합니다. 휴대폰이 뜨거워지고 배터리가 방전될 수 있습니다. 풀은 IP, 지급 주소, 작업자 이름을 봅니다. Android 알림에서 중지하거나 지갑을 잠그세요.',
      'Le processeur reste actif en arrière-plan, même si l’écran est verrouillé ou la batterie faible. Le téléphone peut chauffer et se décharger. La pool voit votre IP, votre adresse de paiement et le nom du worker. Pour arrêter, utilisez la notification Android ou verrouillez le portefeuille.',
      'バックグラウンドでも、画面ロック中や電池残量が少ないときでも CPU を使い続けます。端末の発熱や電池切れの可能性があります。プールには IP、受取アドレス、ワーカー名が伝わります。Android 通知から停止するかウォレットをロックしてください。',
      'La CPU rimane attiva in background anche con schermo bloccato o batteria scarica. Il telefono può scaldarsi ed esaurire la batteria. Il pool vede IP, indirizzo di pagamento e nome del worker. Per fermarti, usa la notifica Android o blocca il portafoglio.',
      'Die CPU arbeitet im Hintergrund weiter, auch bei gesperrtem Bildschirm oder niedrigem Akkustand. Das Gerät kann heiß und der Akku leer werden. Der Pool sieht IP, Auszahlungsadresse und Worker-Namen. Über die Android-Benachrichtigung oder durch Sperren der Wallet beenden.'
    ],
    consent: [
      'I checked the payout address and agree to use this phone’s CPU and battery in the background.',
      '我已核对收款地址，同意在后台使用本机 CPU 和电池挖矿。',
      '지급 주소를 확인했고 백그라운드에서 이 기기의 CPU와 배터리 사용에 동의합니다.',
      'J’ai vérifié l’adresse et j’autorise l’utilisation du processeur et de la batterie en arrière-plan.',
      '受取アドレスを確認し、バックグラウンドでの CPU とバッテリーの使用に同意します。',
      'Ho verificato l’indirizzo e autorizzo l’uso della CPU e della batteria in background.',
      'Ich habe die Auszahlung geprüft und stimme der CPU- und Akkunutzung im Hintergrund zu.'
    ],
    'Confirm start': [
      'Continue to Android confirmation', '继续在安卓系统中确认', 'Android에서 확인하기', 'Confirmer dans Android',
      'Android で確認する', 'Conferma su Android', 'Weiter zur Android-Bestätigung'
    ],
    logical: [
      'thread limit', '线程上限', '스레드 상한', 'threads maximum', 'スレッド上限', 'thread al massimo', 'Threads maximal'
    ],
    explain1: [
      'Light mode builds dataset items as needed from a 256 MiB cache. Each thread uses a 2 MiB scratchpad.',
      '轻量模式按需从 256 MiB 缓存计算数据集条目。每个线程另用 2 MiB 工作区。',
      '경량 모드는 256 MiB 캐시에서 필요할 때 데이터셋 항목을 계산합니다. 스레드당 작업 공간은 2 MiB입니다.',
      'En mode léger, les éléments sont calculés à la demande à partir d’un cache de 256 Mio. Chaque thread dispose de 2 Mio de travail.',
      '軽量モードでは 256 MiB のキャッシュから必要なデータを計算します。各スレッドの作業領域は 2 MiB です。',
      'La modalità leggera calcola i dati su richiesta da una cache di 256 MiB. Ogni thread usa 2 MiB di memoria di lavoro.',
      'Im leichten Modus werden Daten bei Bedarf aus 256 MiB Cache berechnet. Pro Thread kommen 2 MiB Arbeitsspeicher hinzu.'
    ],
    dataset: ['Preparing cache', '准备缓存', '캐시 준비', 'Préparation du cache', 'キャッシュ準備中', 'Preparazione cache', 'Cache wird vorbereitet'],
    dataset_ready: ['Cache ready', '缓存就绪', '캐시 준비 완료', 'Cache prêt', 'キャッシュ準備完了', 'Cache pronta', 'Cache bereit'],
    notifications: [
      'Allow Zecmail notifications in Android settings, including the mining channel, then try again.',
      '请在安卓设置中允许 Zecmail 通知并开启挖矿通知类别，然后重试。',
      'Android 설정에서 채굴 채널을 포함한 Zecmail 알림을 켜고 다시 시도하세요.',
      'Autorisez les notifications de Zecmail, y compris celles du minage, dans les paramètres Android, puis réessayez.',
      'Android 設定で Zecmail の通知と採掘チャンネルを有効にして、もう一度お試しください。',
      'Abilita le notifiche di Zecmail e del canale mining nelle impostazioni Android e riprova.',
      'Zecmail-Benachrichtigungen einschließlich Mining-Kanal in den Android-Einstellungen aktivieren und erneut versuchen.'
    ],
    hot: [
      'Device too warm. Let it cool down before starting again.', '设备温度过高，请等手机冷却后再手动启动。',
      '기기가 너무 뜨겁습니다. 식힌 후 다시 시작하세요.', 'Laissez refroidir le téléphone avant de redémarrer.',
      '端末が熱くなっています。冷めてから再開してください。', 'Lascia raffreddare il telefono prima di riavviare.',
      'Gerät zu heiß. Vor dem Neustart abkühlen lassen.'
    ],
    memory: [
      'Mining requires at least 650 MiB of free memory.', '挖矿至少需要 650 MiB 可用内存。', '최소 650 MiB의 여유 메모리가 필요합니다.',
      'Au moins 650 Mio de mémoire libre sont nécessaires.', '650 MiB 以上の空きメモリが必要です。',
      'Servono almeno 650 MiB di memoria libera.', 'Mindestens 650 MiB freier Arbeitsspeicher erforderlich.'
    ],
    background: [
      'Open this screen to confirm a new session.', '请返回挖矿页面并重新确认启动。', '이 화면에서 새 세션을 확인하세요.',
      'Revenez sur cet écran pour confirmer une nouvelle session.', 'この画面に戻り、新しいセッションを確認してください。',
      'Torna qui e conferma la nuova sessione.', 'Zum Bestätigen einer neuen Sitzung diese Seite öffnen.'
    ],
    unavailable: [
      'The included miner is unavailable on this device.', '此设备无法使用内置矿工。', '이 기기에서는 내장 채굴기를 사용할 수 없습니다.',
      'Le mineur intégré est indisponible sur cet appareil.', 'この端末では内蔵マイナーが使えません。',
      'Il miner integrato non è disponibile su questo dispositivo.', 'Der integrierte Miner ist auf diesem Gerät nicht verfügbar.'
    ],
    denied: [
      'Mining was not authorized.', '未授权启动挖矿。', '채굴 시작이 승인되지 않았습니다.', 'Minage non autorisé.',
      '採掘の開始は許可されませんでした。', 'Mining non autorizzato.', 'Mining wurde nicht genehmigt.'
    ]
  };
  return Object.freeze({
    has:key=>Object.hasOwn(strings,key),
    label:(key,locale)=>Object.hasOwn(strings,key)?strings[key][locales.indexOf(locale)]:undefined
  });
})();
