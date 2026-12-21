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
