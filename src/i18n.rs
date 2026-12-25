//! UI translations. The language is taken from the macOS preferred languages
//! (System Settings → General → Language & Region); `CLEANER_LANG=de` overrides it.

use std::sync::OnceLock;

/// Supported languages, in the column order of [`TABLE`].
const LANGS: [&str; 10] = ["en", "ru", "es", "de", "fr", "pt", "it", "zh", "ja", "ko"];

static LANG: OnceLock<usize> = OnceLock::new();

fn lang() -> usize {
    *LANG.get_or_init(|| {
        let env = std::env::var("CLEANER_LANG").ok();
        let preferred = env.into_iter().chain(sys_locale::get_locales());
        for locale in preferred {
            let code = locale.split(['-', '_']).next().unwrap_or("").to_lowercase();
            if let Some(i) = LANGS.iter().position(|l| *l == code) {
                return i;
            }
        }
        0
    })
}

/// English name of the UI language (used in the AI prompt).
pub fn language_name() -> &'static str {
    ["English", "Russian", "Spanish", "German", "French", "Portuguese", "Italian", "Chinese", "Japanese", "Korean"][lang()]
}

type Row = (&'static str, [&'static str; 10]);

#[rustfmt::skip]
const TABLE: &[Row] = &[
    //              en, ru, es, de, fr, pt, it, zh, ja, ko
    ("fda_missing", [
        "No Full Disk Access — some caches can't be found.",
        "Нет полного доступа к диску — часть кешей не будет найдена.",
        "Sin acceso total al disco: algunas cachés no se encontrarán.",
        "Kein Festplattenvollzugriff – einige Caches werden nicht gefunden.",
        "Pas d'accès complet au disque : certains caches ne seront pas trouvés.",
        "Sem acesso total ao disco: alguns caches não serão encontrados.",
        "Nessun accesso completo al disco: alcune cache non verranno trovate.",
        "没有完全磁盘访问权限，部分缓存将无法找到。",
        "フルディスクアクセスがありません。一部のキャッシュが見つかりません。",
        "전체 디스크 접근 권한이 없어 일부 캐시를 찾을 수 없습니다.",
    ]),
    ("fda_grant", [
        "Grant Full Disk Access", "Дать полный доступ к диску", "Conceder acceso total al disco",
        "Festplattenvollzugriff erteilen", "Accorder l'accès complet au disque", "Conceder acesso total ao disco",
        "Concedi accesso completo al disco", "授予完全磁盘访问权限", "フルディスクアクセスを許可", "전체 디스크 접근 허용",
    ]),
    ("fda_steps", [
        "System Settings and a Finder window will open. Open Full Disk Access in Settings, drag Cleaner there from Finder and switch it on.",
        "Откроются Системные настройки и окно Finder. Откройте в настройках «Полный доступ к диску», перетащите туда Cleaner из Finder и включите его.",
        "Se abrirán Ajustes del Sistema y una ventana del Finder. Abre «Acceso total al disco» en Ajustes, arrastra allí Cleaner desde el Finder y actívalo.",
        "Die Systemeinstellungen und ein Finder-Fenster werden geöffnet. Öffne dort „Festplattenvollzugriff“, zieh Cleaner aus dem Finder hinein und schalte es ein.",
        "Les Réglages Système et une fenêtre du Finder vont s'ouvrir. Ouvrez « Accès complet au disque » dans les réglages, faites-y glisser Cleaner depuis le Finder et activez-le.",
        "Os Ajustes do Sistema e uma janela do Finder serão abertos. Abra “Acesso Total ao Disco” nos Ajustes, arraste o Cleaner do Finder para lá e ative-o.",
        "Si apriranno Impostazioni di Sistema e una finestra del Finder. Apri “Accesso completo al disco”, trascinaci Cleaner dal Finder e attivalo.",
        "将打开“系统设置”和一个访达窗口。请在设置中打开“完全磁盘访问权限”，把访达中的 Cleaner 拖进去并打开开关。",
        "システム設定とFinderウインドウが開きます。設定で「フルディスクアクセス」を開き、FinderからCleanerをドラッグしてオンにしてください。",
        "시스템 설정과 Finder 윈도우가 열립니다. 설정에서 ‘전체 디스크 접근 권한’을 열고 Finder에서 Cleaner를 끌어다 놓은 다음 켜십시오.",
    ]),
    ("continue", [
        "Continue", "Продолжить", "Continuar", "Fortfahren", "Continuer", "Continuar", "Continua", "继续", "続ける", "계속",
    ]),
    ("confirm_docker", [
        "Docker images and build cache don't go to the Trash: they are deleted permanently. Images built on this Mac will have to be built again.",
        "Образы и кеш Docker не попадают в Корзину, а удаляются навсегда. Образы, собранные на этом Mac, придётся собирать заново.",
        "Las imágenes y la caché de Docker no van a la Papelera: se eliminan para siempre. Las imágenes creadas en este Mac habrá que volver a crearlas.",
        "Docker-Images und der Build-Cache kommen nicht in den Papierkorb, sie werden endgültig gelöscht. Auf diesem Mac erstellte Images müssen neu erstellt werden.",
        "Les images et le cache Docker ne vont pas dans la corbeille : ils sont supprimés définitivement. Les images créées sur ce Mac devront être recréées.",
        "As imagens e o cache do Docker não vão para o Lixo: são excluídos definitivamente. As imagens criadas neste Mac terão de ser criadas de novo.",
        "Le immagini e la cache di Docker non vanno nel Cestino: vengono eliminate definitivamente. Le immagini create su questo Mac andranno ricreate.",
        "Docker 镜像和构建缓存不会进入废纸篓，而是被永久删除。在这台 Mac 上构建的镜像需要重新构建。",
        "Dockerのイメージとビルドキャッシュはゴミ箱に入らず、完全に削除されます。このMacでビルドしたイメージは再ビルドが必要です。",
        "Docker 이미지와 빌드 캐시는 휴지통으로 이동하지 않고 영구적으로 삭제됩니다. 이 Mac에서 빌드한 이미지는 다시 빌드해야 합니다.",
    ]),
    ("confirm_volumes", [
        "Docker volumes with everything in them will be deleted permanently, databases too: {names}. This can't be undone.",
        "Тома Docker будут удалены навсегда со всем содержимым, в том числе с базами данных: {names}. Отменить это нельзя.",
        "Los volúmenes de Docker se eliminarán para siempre con todo su contenido, también las bases de datos: {names}. No se puede deshacer.",
        "Docker-Volumes werden mit ihrem gesamten Inhalt endgültig gelöscht, auch Datenbanken: {names}. Das kann nicht rückgängig gemacht werden.",
        "Les volumes Docker seront supprimés définitivement avec tout leur contenu, bases de données comprises : {names}. Cette action est irréversible.",
        "Os volumes do Docker serão excluídos definitivamente com todo o conteúdo, inclusive bancos de dados: {names}. Isso não pode ser desfeito.",
        "I volumi Docker verranno eliminati definitivamente con tutto il contenuto, database compresi: {names}. L'operazione è irreversibile.",
        "Docker 卷及其全部内容（包括数据库）将被永久删除：{names}。此操作无法撤销。",
        "Dockerボリュームは、データベースを含むすべての内容とともに完全に削除されます: {names}。この操作は取り消せません。",
        "Docker 볼륨이 데이터베이스를 포함한 모든 내용과 함께 영구적으로 삭제됩니다: {names}. 이 작업은 취소할 수 없습니다.",
    ]),
    ("docker_not_running", [
        "Docker is not running.", "Docker не запущен.", "Docker no está en ejecución.", "Docker läuft nicht.",
        "Docker n'est pas lancé.", "O Docker não está em execução.", "Docker non è in esecuzione.", "Docker 未运行。",
        "Dockerが起動していません。", "Docker가 실행 중이 아닙니다.",
    ]),
    ("scanning", [
        "Scanning…", "Сканирование…", "Analizando…", "Wird gescannt…", "Analyse…",
        "Analisando…", "Scansione…", "正在扫描…", "スキャン中…", "검사 중…",
    ]),
    ("deleting", [
        "Deleting…", "Удаление…", "Eliminando…", "Wird gelöscht…", "Suppression…",
        "Excluindo…", "Eliminazione…", "正在删除…", "削除中…", "삭제 중…",
    ]),
    ("found", [
        "Found: {n} · {size}", "Найдено: {n} · {size}", "Encontrado: {n} · {size}", "Gefunden: {n} · {size}",
        "Trouvé : {n} · {size}", "Encontrado: {n} · {size}", "Trovati: {n} · {size}", "已找到：{n} · {size}",
        "検出：{n} · {size}", "발견: {n} · {size}",
    ]),
    ("freed", [
        "Freed: {size}", "Освобождено: {size}", "Liberado: {size}", "Freigegeben: {size}", "Libéré : {size}",
        "Liberado: {size}", "Liberati: {size}", "已释放：{size}", "解放：{size}", "확보: {size}",
    ]),
    ("trashed", [
        "Moved to the Trash: {size}", "Перемещено в Корзину: {size}", "Movido a la Papelera: {size}",
        "In den Papierkorb gelegt: {size}", "Placé dans la corbeille : {size}", "Movido para o Lixo: {size}",
        "Spostati nel Cestino: {size}", "已移到废纸篓：{size}", "ゴミ箱に移動：{size}", "휴지통으로 이동: {size}",
    ]),
    ("other_disk", [
        "another disk is mounted inside, eject it first", "внутри подключён другой диск, сначала извлеките его",
        "hay otro disco montado dentro; expúlsalo primero", "darin ist ein anderes Volume aktiviert, wirf es zuerst aus",
        "un autre disque est monté à l'intérieur, éjectez-le d'abord", "há outro disco montado dentro; ejete-o primeiro",
        "all'interno è montato un altro disco, espellilo prima", "其中装载了另一个磁盘，请先将其推出",
        "内部に別のディスクがマウントされています。先に取り出してください", "안에 다른 디스크가 마운트되어 있습니다. 먼저 추출하십시오",
    ]),
    ("by_hand", [
        "Installers, named Docker images and Docker volumes are left out: select those you don't need yourself.",
        "Кроме установщиков, образов Docker с именем и томов Docker: ненужные отметьте сами.",
        "Se omiten los instaladores, las imágenes de Docker con nombre y los volúmenes de Docker: selecciona tú los que no necesites.",
        "Ohne Installationsprogramme, benannte Docker-Images und Docker-Volumes: Wähle selbst aus, was du nicht brauchst.",
        "Sauf les programmes d'installation, les images Docker nommées et les volumes Docker : sélectionnez vous-même ceux dont vous n'avez pas besoin.",
        "Exceto instaladores, imagens do Docker com nome e volumes do Docker: selecione você mesmo os que não precisa.",
        "Esclusi i programmi di installazione, le immagini Docker con nome e i volumi Docker: seleziona tu quelli che non ti servono.",
        "不包括安装程序、有名称的 Docker 镜像和 Docker 卷：请自行选择不需要的项目。",
        "インストーラ、名前付きのDockerイメージ、Dockerボリュームは除きます。不要なものは自分で選択してください。",
        "설치 프로그램, 이름이 있는 Docker 이미지, Docker 볼륨은 제외됩니다. 필요 없는 항목은 직접 선택하십시오.",
    ]),
    ("rules_invalid", [
        "Mistakes in your rules: {n}. {err}", "Ошибки в ваших правилах: {n}. {err}", "Errores en tus reglas: {n}. {err}",
        "Fehler in deinen Regeln: {n}. {err}", "Erreurs dans vos règles : {n}. {err}", "Erros nas suas regras: {n}. {err}",
        "Errori nelle tue regole: {n}. {err}", "您的规则中有错误：{n}。{err}", "ルールの誤り：{n}。{err}", "규칙의 오류: {n}. {err}",
    ]),
    ("rules_outdated", [
        "The built-in rules have changed, but you use your own copy. The AI instructions button helps to update it.",
        "Встроенные правила изменились, а у вас своя копия. Обновить её поможет кнопка «Инструкция для ИИ».",
        "Las reglas integradas han cambiado, pero usas tu propia copia. El botón de instrucciones para la IA ayuda a actualizarla.",
        "Die integrierten Regeln wurden geändert, du verwendest aber eine eigene Kopie. Die Schaltfläche mit der KI-Anleitung hilft beim Aktualisieren.",
        "Les règles intégrées ont changé, mais vous utilisez votre propre copie. Le bouton des instructions pour l'IA aide à la mettre à jour.",
        "As regras integradas mudaram, mas você usa sua própria cópia. O botão de instruções para a IA ajuda a atualizá-la.",
        "Le regole integrate sono cambiate, ma usi una tua copia. Il pulsante delle istruzioni per l'IA aiuta ad aggiornarla.",
        "内置规则已更改，但您使用的是自己的副本。“AI 说明”按钮可帮助您更新。",
        "内蔵ルールが変更されましたが、独自のコピーを使用中です。AI向け指示のボタンが更新に役立ちます。",
        "기본 규칙이 변경되었지만 사용자 사본을 사용 중입니다. AI 지침 버튼으로 업데이트할 수 있습니다.",
    ]),
    ("selected", [
        "Selected: {n} · {size}", "Выбрано: {n} · {size}", "Seleccionado: {n} · {size}", "Ausgewählt: {n} · {size}",
        "Sélectionné : {n} · {size}", "Selecionado: {n} · {size}", "Selezionati: {n} · {size}", "已选择：{n} · {size}",
        "選択済み：{n} · {size}", "선택됨: {n} · {size}",
    ]),
    ("stop", [
        "Stop", "Остановить", "Detener", "Stoppen", "Arrêter", "Parar", "Interrompi", "停止", "停止", "중지",
    ]),
    ("rescan", [
        "Scan again", "Сканировать заново", "Volver a analizar", "Erneut scannen", "Relancer l'analyse",
        "Analisar novamente", "Scansiona di nuovo", "重新扫描", "再スキャン", "다시 검사",
    ]),
    ("nothing", [
        "Nothing to clean", "Нечего удалять", "Nada que limpiar", "Nichts zu bereinigen", "Rien à nettoyer",
        "Nada para limpar", "Niente da pulire", "没有可清理的内容", "削除できる項目はありません", "정리할 항목이 없습니다",
    ]),
    ("to_trash", [
        "Move to Trash", "В Корзину", "Mover a la Papelera", "In den Papierkorb", "Mettre à la corbeille",
        "Mover para o Lixo", "Sposta nel Cestino", "移到废纸篓", "ゴミ箱に入れる", "휴지통으로 이동",
    ]),
    ("confirm_title", [
        "Delete selected items?", "Удалить выбранное?", "¿Eliminar los elementos seleccionados?",
        "Ausgewählte Objekte löschen?", "Supprimer les éléments sélectionnés ?", "Excluir os itens selecionados?",
        "Eliminare gli elementi selezionati?", "删除所选项目？", "選択した項目を削除しますか？", "선택한 항목을 삭제하시겠습니까?",
    ]),
    ("confirm_trash", [
        "The items will be moved to the Trash.", "Объекты будут перемещены в Корзину.",
        "Los elementos se moverán a la Papelera.", "Die Objekte werden in den Papierkorb gelegt.",
        "Les éléments seront placés dans la corbeille.", "Os itens serão movidos para o Lixo.",
        "Gli elementi verranno spostati nel Cestino.", "这些项目将被移到废纸篓。", "項目はゴミ箱に移動されます。",
        "항목이 휴지통으로 이동됩니다.",
    ]),
    ("confirm_permanent", [
        "The items will be deleted permanently.", "Объекты будут удалены навсегда.",
        "Los elementos se eliminarán definitivamente.", "Die Objekte werden endgültig gelöscht.",
        "Les éléments seront supprimés définitivement.", "Os itens serão excluídos permanentemente.",
        "Gli elementi verranno eliminati definitivamente.", "这些项目将被永久删除。", "項目は完全に削除されます。",
        "항목이 영구적으로 삭제됩니다.",
    ]),
    ("delete", [
        "Delete", "Удалить", "Eliminar", "Löschen", "Supprimer", "Excluir", "Elimina", "删除", "削除", "삭제",
    ]),
    ("cancel", [
        "Cancel", "Отмена", "Cancelar", "Abbrechen", "Annuler", "Cancelar", "Annulla", "取消", "キャンセル", "취소",
    ]),
    ("empty_trash", [
        "Empty Trash", "Очистить Корзину", "Vaciar Papelera", "Papierkorb entleeren", "Vider la corbeille",
        "Esvaziar Lixo", "Svuota il Cestino", "清倒废纸篓", "ゴミ箱を空にする", "휴지통 비우기",
    ]),
    ("trash_is_empty", [
        "Trash is empty", "Корзина пуста", "La Papelera está vacía", "Papierkorb ist leer", "La corbeille est vide",
        "O Lixo está vazio", "Il Cestino è vuoto", "废纸篓为空", "ゴミ箱は空です", "휴지통이 비어 있음",
    ]),
    ("emptying_trash", [
        "Emptying Trash…", "Очистка Корзины…", "Vaciando Papelera…", "Papierkorb wird entleert…",
        "Vidage de la corbeille…", "Esvaziando o Lixo…", "Svuotamento del Cestino…", "正在清倒废纸篓…",
        "ゴミ箱を空にしています…", "휴지통 비우는 중…",
    ]),
    ("empty_trash_title", [
        "Are you sure you want to permanently erase the items in the Trash?",
        "Вы действительно хотите навсегда удалить объекты из Корзины?",
        "¿Seguro que quieres eliminar permanentemente los ítems de la Papelera?",
        "Möchtest du die Objekte im Papierkorb wirklich endgültig löschen?",
        "Voulez-vous vraiment supprimer définitivement les éléments de la corbeille ?",
        "Deseja apagar permanentemente os itens do Lixo?",
        "Vuoi davvero eliminare definitivamente gli elementi nel Cestino?",
        "确定要永久抹掉废纸篓中的项目吗？",
        "ゴミ箱の項目を完全に消去してもよろしいですか？",
        "휴지통에 있는 항목을 영구적으로 지우시겠습니까?",
    ]),
    ("cannot_undo", [
        "You can't undo this action.", "Это действие нельзя отменить.", "Esta acción no se puede deshacer.",
        "Dieser Vorgang kann nicht widerrufen werden.", "Cette action est irréversible.",
        "Esta ação não pode ser desfeita.", "Questa azione non può essere annullata.", "此操作无法撤销。",
        "この操作は取り消せません。", "이 동작은 실행 취소할 수 없습니다.",
    ]),
    ("trash_emptied", [
        "Trash emptied.", "Корзина очищена.", "Papelera vaciada.", "Papierkorb entleert.", "Corbeille vidée.",
        "Lixo esvaziado.", "Cestino svuotato.", "废纸篓已清倒。", "ゴミ箱を空にしました。", "휴지통을 비웠습니다.",
    ]),
    ("trash_failed", [
        "Couldn't empty the Trash: {err}", "Не удалось очистить Корзину: {err}",
        "No se pudo vaciar la Papelera: {err}", "Papierkorb konnte nicht entleert werden: {err}",
        "Impossible de vider la corbeille : {err}", "Não foi possível esvaziar o Lixo: {err}",
        "Impossibile svuotare il Cestino: {err}", "无法清倒废纸篓：{err}", "ゴミ箱を空にできませんでした：{err}",
        "휴지통을 비울 수 없습니다: {err}",
    ]),
    ("finder_denied", [
        "No permission to control Finder (Privacy & Security → Automation).",
        "Нет разрешения управлять Finder (Конфиденциальность и безопасность → Автоматизация).",
        "Sin permiso para controlar Finder (Privacidad y seguridad → Automatización).",
        "Keine Berechtigung, den Finder zu steuern (Datenschutz & Sicherheit → Automation).",
        "Pas d'autorisation pour contrôler le Finder (Confidentialité et sécurité → Automatisation).",
        "Sem permissão para controlar o Finder (Privacidade e Segurança → Automação).",
        "Nessun permesso per controllare il Finder (Privacy e sicurezza → Automazione).",
        "没有控制“访达”的权限（隐私与安全性 → 自动化）。",
        "Finder を制御する権限がありません（プライバシーとセキュリティ → オートメーション）。",
        "Finder를 제어할 권한이 없습니다(개인정보 보호 및 보안 → 자동화).",
    ]),
    ("rules", [
        "Rules", "Правила", "Reglas", "Regeln", "Règles", "Regras", "Regole", "规则", "ルール", "규칙",
    ]),
    ("rules_error", [
        "Error in {path}: {err}. Using built-in rules.", "Ошибка в {path}: {err}. Используются встроенные правила.",
        "Error en {path}: {err}. Se usan las reglas integradas.", "Fehler in {path}: {err}. Integrierte Regeln werden verwendet.",
        "Erreur dans {path} : {err}. Règles intégrées utilisées.", "Erro em {path}: {err}. Usando regras integradas.",
        "Errore in {path}: {err}. Uso delle regole integrate.", "{path} 出错：{err}。使用内置规则。",
        "{path} のエラー：{err}。内蔵ルールを使用します。", "{path} 오류: {err}. 기본 규칙을 사용합니다.",
    ]),
    ("scan_stopped", [
        "Scan stopped.", "Сканирование остановлено.", "Análisis detenido.", "Scan gestoppt.", "Analyse arrêtée.",
        "Análise interrompida.", "Scansione interrotta.", "扫描已停止。", "スキャンを停止しました。", "검사가 중지되었습니다.",
    ]),
    ("errors", [
        "Errors: {n}", "Ошибки: {n}", "Errores: {n}", "Fehler: {n}", "Erreurs : {n}", "Erros: {n}",
        "Errori: {n}", "错误：{n}", "エラー：{n}", "오류: {n}",
    ]),
    ("no_access", [
        "No access: {path}", "Нет доступа: {path}", "Sin acceso: {path}", "Kein Zugriff: {path}",
        "Accès refusé : {path}", "Sem acesso: {path}", "Nessun accesso: {path}", "无法访问：{path}",
        "アクセスできません：{path}", "접근 불가: {path}",
    ]),
    ("unsafe_path", [
        "outside the safe area", "вне безопасной зоны", "fuera de la zona segura", "außerhalb des sicheren Bereichs",
        "hors de la zone sûre", "fora da área segura", "fuori dall'area sicura", "不在安全范围内", "安全な範囲外",
        "안전 영역 밖",
    ]),
    ("ai_button", [
        "AI instructions", "Инструкция для ИИ", "Instrucciones para IA", "Anleitung für KI", "Instructions pour l'IA",
        "Instruções para IA", "Istruzioni per l'IA", "AI 指令", "AI への指示", "AI 지침",
    ]),
    ("ai_intro", [
        "Paste this prompt into an AI assistant (e.g. Claude Code) on this Mac — it will review and extend the rules.",
        "Вставьте этот промт в ИИ-ассистента (например, Claude Code) на этом Mac — он проверит и дополнит правила.",
        "Pega este prompt en un asistente de IA (p. ej., Claude Code) en este Mac: revisará y ampliará las reglas.",
        "Füge diesen Prompt in einen KI-Assistenten (z. B. Claude Code) auf diesem Mac ein – er prüft und ergänzt die Regeln.",
        "Collez ce prompt dans un assistant IA (p. ex. Claude Code) sur ce Mac : il vérifiera et complétera les règles.",
        "Cole este prompt num assistente de IA (ex.: Claude Code) neste Mac: ele vai revisar e ampliar as regras.",
        "Incolla questo prompt in un assistente IA (ad es. Claude Code) su questo Mac: controllerà e amplierà le regole.",
        "将此提示粘贴到这台 Mac 上的 AI 助手（例如 Claude Code）中，它会检查并补充规则。",
        "このプロンプトをこの Mac の AI アシスタント（Claude Code など）に貼り付けると、ルールを確認して追加します。",
        "이 프롬프트를 이 Mac의 AI 어시스턴트(예: Claude Code)에 붙여 넣으면 규칙을 검토하고 보완합니다.",
    ]),
    ("copy", [
        "Copy", "Копировать", "Copiar", "Kopieren", "Copier", "Copiar", "Copia", "复制", "コピー", "복사",
    ]),
    ("copied", [
        "Copied", "Скопировано", "Copiado", "Kopiert", "Copié", "Copiado", "Copiato", "已复制", "コピーしました", "복사됨",
    ]),
    ("close", [
        "Close", "Закрыть", "Cerrar", "Schließen", "Fermer", "Fechar", "Chiudi", "关闭", "閉じる", "닫기",
    ]),
    ("tagline", [
        "Finds caches, logs and build leftovers that can be deleted safely.",
        "Находит кеши, логи и остатки сборок, которые можно спокойно удалить.",
        "Encuentra cachés, registros y restos de compilación que se pueden eliminar sin riesgo.",
        "Findet Caches, Protokolle und Build-Reste, die gefahrlos gelöscht werden können.",
        "Trouve les caches, journaux et restes de compilation à supprimer sans risque.",
        "Encontra caches, logs e restos de compilação que podem ser excluídos com segurança.",
        "Trova cache, log e residui di compilazione che si possono eliminare senza rischi.",
        "查找可以安全删除的缓存、日志和构建残留。",
        "安全に削除できるキャッシュ、ログ、ビルドの残りを探します。",
        "안전하게 삭제할 수 있는 캐시, 로그, 빌드 잔여 파일을 찾습니다.",
    ]),
    ("scan", [
        "Scan", "Сканировать", "Analizar", "Scannen", "Analyser", "Analisar", "Scansiona", "扫描", "スキャン", "검사",
    ]),
    ("show_in_finder", [
        "Show in Finder", "Показать в Finder", "Mostrar en el Finder", "Im Finder zeigen", "Afficher dans le Finder",
        "Mostrar no Finder", "Mostra nel Finder", "在访达中显示", "Finderに表示", "Finder에서 보기",
    ]),
    // Storage panel; named like in System Settings → General → Storage.
    ("disk_used", [
        "{used} of {total} used", "Занято {used} из {total}", "{used} de {total} en uso", "{used} von {total} belegt",
        "{used} sur {total} utilisés", "{used} de {total} usados", "{used} di {total} utilizzati", "已使用 {used}（共 {total}）",
        "{total}中{used}使用済み", "{total} 중 {used} 사용됨",
    ]),
    ("disk_free", [
        "Free space", "Свободно", "Espacio libre", "Freier Speicher", "Espace libre", "Espaço livre",
        "Spazio libero", "可用空间", "空き容量", "여유 공간",
    ]),
    ("disk_apps", [
        "Applications", "Приложения", "Aplicaciones", "Programme", "Applications", "Aplicativos",
        "Applicazioni", "应用程序", "アプリケーション", "응용 프로그램",
    ]),
    ("disk_developer", [
        "Developer", "Разработка", "Desarrollador", "Entwickler", "Développeur", "Desenvolvedor",
        "Sviluppatore", "开发者", "デベロッパ", "개발자",
    ]),
    ("disk_documents", [
        "Documents", "Документы", "Documentos", "Dokumente", "Documents", "Documentos",
        "Documenti", "文稿", "書類", "문서",
    ]),
    ("disk_photos", [
        "Photos", "Фото", "Fotos", "Fotos", "Photos", "Fotos", "Foto", "照片", "写真", "사진",
    ]),
    ("disk_mail", [
        "Mail", "Почта", "Mail", "Mail", "Mail", "Mail", "Mail", "邮件", "メール", "Mail",
    ]),
    ("disk_system", [
        "System Data", "Системные данные", "Datos del sistema", "Systemdaten", "Données système", "Dados do Sistema",
        "Dati di sistema", "系统数据", "システムデータ", "시스템 데이터",
    ]),

    ("units", [
        "B KB MB GB TB", "Б КБ МБ ГБ ТБ", "B KB MB GB TB", "B KB MB GB TB", "o Ko Mo Go To",
        "B KB MB GB TB", "B KB MB GB TB", "B KB MB GB TB", "B KB MB GB TB", "B KB MB GB TB",
    ]),

    // Categories (`category = "..."` in rules.toml).
    ("cat:dev", [
        "Development", "Разработка", "Desarrollo", "Entwicklung", "Développement",
        "Desenvolvimento", "Sviluppo", "开发", "開発", "개발",
    ]),
    ("cat:ide", ["IDE", "IDE", "IDE", "IDE", "IDE", "IDE", "IDE", "IDE", "IDE", "IDE"]),
    ("cat:apps", ["Apps", "Приложения", "Apps", "Apps", "Apps", "Apps", "App", "应用", "アプリ", "앱"]),
    ("cat:caches", ["Caches", "Кеши", "Cachés", "Caches", "Caches", "Caches", "Cache", "缓存", "キャッシュ", "캐시"]),
    ("cat:logs", ["Logs", "Логи", "Registros", "Protokolle", "Journaux", "Logs", "Log", "日志", "ログ", "로그"]),
    ("cat:downloads", [
        "Downloads", "Загрузки", "Descargas", "Downloads", "Téléchargements", "Downloads", "Download", "下载",
        "ダウンロード", "다운로드",
    ]),
    ("cat:volumes", [
        "Docker volumes", "Тома Docker", "Volúmenes de Docker", "Docker-Volumes", "Volumes Docker", "Volumes do Docker",
        "Volumi Docker", "Docker 卷", "Dockerボリューム", "Docker 볼륨",
    ]),
    ("cat:projects", [
        "Projects", "Проекты", "Proyectos", "Projekte", "Projets", "Projetos", "Progetti", "项目", "プロジェクト", "프로젝트",
    ]),

    // Generic rule names (`name = "..."` in rules.toml); product names stay as they are.
    ("App cache", [
        "App cache", "Кеш приложения", "Caché de app", "App-Cache", "Cache d'app", "Cache de app", "Cache app",
        "应用缓存", "アプリのキャッシュ", "앱 캐시",
    ]),
    ("Browser & app cache", [
        "Browser & app cache", "Кеш браузеров и приложений", "Caché de navegador y apps", "Browser- und App-Cache",
        "Cache navigateur et apps", "Cache de navegador e apps", "Cache browser e app", "浏览器和应用缓存",
        "ブラウザとアプリのキャッシュ", "브라우저 및 앱 캐시",
    ]),
    ("Logs", ["Logs", "Логи", "Registros", "Protokolle", "Journaux", "Logs", "Log", "日志", "ログ", "로그"]),
    ("Installers", [
        "Installers", "Установщики", "Instaladores", "Installationsprogramme", "Installateurs", "Instaladores",
        "Programmi di installazione", "安装器", "インストーラ", "설치 프로그램",
    ]),
    ("Mail attachments", [
        "Mail attachments", "Вложения Mail", "Adjuntos de Mail", "Mail-Anhänge", "Pièces jointes Mail",
        "Anexos do Mail", "Allegati di Mail", "邮件附件", "メールの添付ファイル", "Mail 첨부 파일",
    ]),
    ("Docker volume", [
        "Docker volume, may hold data", "Том Docker, внутри могут быть данные", "Volumen de Docker, puede contener datos",
        "Docker-Volume, kann Daten enthalten", "Volume Docker, peut contenir des données",
        "Volume do Docker, pode conter dados", "Volume Docker, può contenere dati", "Docker 卷，可能包含数据",
        "Dockerボリューム（データを含む可能性あり）", "Docker 볼륨, 데이터가 있을 수 있음",
    ]),
    ("Old Claude Code versions", [
        "Old Claude Code version", "Старая версия Claude Code", "Versión antigua de Claude Code", "Alte Claude-Code-Version",
        "Ancienne version de Claude Code", "Versão antiga do Claude Code", "Vecchia versione di Claude Code",
        "旧版 Claude Code", "Claude Codeの旧バージョン", "이전 Claude Code 버전",
    ]),
    ("Docker image", [
        "Docker image", "Образ Docker", "Imagen de Docker", "Docker-Image", "Image Docker", "Imagem do Docker",
        "Immagine Docker", "Docker 镜像", "Dockerイメージ", "Docker 이미지",
    ]),
    ("Docker build cache", [
        "Docker build cache", "Кеш сборки Docker", "Caché de compilación de Docker", "Docker-Build-Cache",
        "Cache de build Docker", "Cache de build do Docker", "Cache di build Docker", "Docker 构建缓存",
        "Dockerビルドキャッシュ", "Docker 빌드 캐시",
    ]),
    ("Simulator caches", [
        "Simulator caches", "Кеш симуляторов", "Caché de simuladores", "Simulator-Caches", "Caches des simulateurs",
        "Cache de simuladores", "Cache dei simulatori", "模拟器缓存", "シミュレータのキャッシュ", "시뮬레이터 캐시",
    ]),
];

fn lookup(key: &str) -> Option<&'static str> {
    TABLE.iter().find(|(k, _)| *k == key).map(|(_, v)| v[lang()])
}

/// Translated string for `key` (the key itself if missing).
pub fn t(key: &'static str) -> &'static str {
    lookup(key).unwrap_or(key)
}

/// Translated string with `{name}` placeholders filled in.
pub fn tf(key: &'static str, args: &[(&str, &str)]) -> String {
    let mut s = t(key).to_string();
    for (k, v) in args {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

/// Translates a rule name or category from rules.toml, falling back to the text itself.
pub fn rule_text(text: &str) -> String {
    lookup(text).map(str::to_string).unwrap_or_else(|| text.to_string())
}

pub fn category(key: &str) -> String {
    lookup(&format!("cat:{key}")).map(str::to_string).unwrap_or_else(|| key.to_string())
}

pub fn size_units() -> Vec<&'static str> {
    t("units").split(' ').collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_row_is_filled() {
        for (k, v) in super::TABLE {
            assert!(v.iter().all(|s| !s.is_empty()), "empty translation for {k}");
        }
    }
}
