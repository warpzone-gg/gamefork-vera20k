//! *(VERA, Warpzone fork)* The warp menu's own text in the
//! Warpzone languages (en, de, fr, es, ru, zh-Hans), following VERA's
//! interface language (`crate::i18n`, which takes the Warpzone launcher's
//! language unless VERA's Options picked one).
//!
//! Each row is the English text first, then its translations; a text that
//! is not in the table (a player's or a map's name) shows as it is. `{name}`
//! marks a value [`tf`] fills in. The game's own names (countries, maps,
//! bot titles such as "Vanguard") stay as the game files have them.

/// Column of each language in [`TEXTS`].
fn column() -> usize {
    let tag = crate::i18n::selected_language();
    let primary = tag.split(['-', '_']).next().unwrap_or("");
    match primary.to_ascii_lowercase().as_str() {
        "de" => 1,
        "fr" => 2,
        "es" => 3,
        "ru" => 4,
        "zh" => 5,
        _ => 0,
    }
}

/// `english` in the interface language, or as it is when the table lacks it.
pub(crate) fn t(english: &str) -> String {
    let column = column();
    TEXTS
        .iter()
        .find(|row| row[0] == english)
        .map_or(english, |row| row[column])
        .to_owned()
}

/// [`t`] with each `{name}` replaced by its value.
pub(crate) fn tf(english: &str, values: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut text = t(english);
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), &value.to_string());
    }
    text
}

#[rustfmt::skip]
const TEXTS: &[[&str; 6]] = &[
    // Page titles.
    ["WARP MENU", "WARP-MENÜ", "MENU WARP", "MENÚ WARP", "МЕНЮ WARP", "跃迁菜单"],
    ["PLAYERS", "SPIELER", "JOUEURS", "JUGADORES", "ИГРОКИ", "玩家"],
    ["CHANGE MODE", "MODUS ÄNDERN", "CHANGER DE MODE", "CAMBIAR MODO", "СМЕНИТЬ РЕЖИМ", "更改模式"],
    ["RULES NOW", "REGELN JETZT", "RÈGLES EN COURS", "REGLAS AHORA", "ПРАВИЛА СЕЙЧАС", "即时规则"],
    ["SWITCH GAME", "SPIEL WECHSELN", "CHANGER DE JEU", "CAMBIAR DE JUEGO", "СМЕНИТЬ ИГРУ", "切换游戏"],
    // The original sidebar's touch menu on a cameo (`touch_ui`).
    ["Endless", "Endlos", "Sans fin", "Sin fin", "Без конца", "无限"],
    ["Hold", "Anhalten", "Suspendre", "Pausar", "Пауза", "暂停"],
    ["Cancel", "Abbrechen", "Annuler", "Cancelar", "Отмена", "取消"],
    // Actions.
    ["Resume", "Weiter", "Reprendre", "Continuar", "Продолжить", "继续"],
    ["Change mode", "Modus ändern", "Changer de mode", "Cambiar modo", "Сменить режим", "更改模式"],
    ["Switch game", "Spiel wechseln", "Changer de jeu", "Cambiar de juego", "Сменить игру", "切换游戏"],
    ["Players", "Spieler", "Joueurs", "Jugadores", "Игроки", "玩家"],
    ["Rules now", "Regeln jetzt", "Règles en cours", "Reglas ahora", "Правила сейчас", "即时规则"],
    ["Game options", "Spieloptionen", "Options du jeu", "Opciones del juego", "Настройки игры", "游戏选项"],
    ["Debug profiler", "Debug-Profiler", "Profileur de débogage", "Perfilador de depuración", "Профайлер отладки", "调试分析器"],
    ["Hide unit upgrades", "Einheiten-Upgrades ausblenden", "Masquer les améliorations", "Ocultar mejoras de unidades", "Скрыть улучшения юнитов", "隐藏单位升级"],
    ["Show unit upgrades", "Einheiten-Upgrades zeigen", "Afficher les améliorations", "Mostrar mejoras de unidades", "Показать улучшения юнитов", "显示单位升级"],
    ["Skip 1 minute", "1 Minute vorspulen", "Avancer d'1 minute", "Saltar 1 minuto", "Пропустить 1 минуту", "快进 1 分钟"],
    ["Skip 5 minutes", "5 Minuten vorspulen", "Avancer de 5 minutes", "Saltar 5 minutos", "Пропустить 5 минут", "快进 5 分钟"],
    ["Quit to menu (hold)", "Zum Menü (halten)", "Quitter vers le menu (maintenir)", "Salir al menú (mantener)", "Выйти в меню (удерживать)", "退出到菜单（按住）"],
    ["Take", "Übernehmen", "Prendre", "Tomar", "Взять", "接管"],
    ["Nobody", "Niemand", "Personne", "Nadie", "Никто", "无人"],
    ["AI easy", "KI leicht", "IA facile", "IA fácil", "ИИ лёгкий", "AI 简单"],
    ["AI normal", "KI normal", "IA normale", "IA normal", "ИИ средний", "AI 普通"],
    ["AI brutal", "KI brutal", "IA brutale", "IA brutal", "ИИ жестокий", "AI 残酷"],
    ["Bot", "Bot", "Bot", "Bot", "Бот", "机器人"],
    ["Add bot House", "Bot-Haus hinzufügen", "Ajouter une maison bot", "Añadir casa bot", "Добавить дом бота", "添加机器人阵营"],
    ["Add allied bot House", "Verbündetes Bot-Haus hinzufügen", "Ajouter une maison bot alliée", "Añadir casa bot aliada", "Добавить союзный дом бота", "添加盟友机器人阵营"],
    ["Remove (hold)", "Entfernen (halten)", "Retirer (maintenir)", "Quitar (mantener)", "Удалить (удерживать)", "移除（按住）"],
    ["Back", "Zurück", "Retour", "Atrás", "Назад", "返回"],
    ["Select", "Auswählen", "Choisir", "Elegir", "Выбрать", "选择"],
    ["Change", "Ändern", "Modifier", "Cambiar", "Изменить", "更改"],
    ["Used by the next online match", "Gilt für das nächste Online-Match", "Pour la prochaine partie en ligne", "Para la próxima partida en línea", "Для следующего онлайн-матча", "用于下一场在线对战"],
    ["New match with these settings", "Neues Match mit diesen Einstellungen", "Nouvelle partie avec ces réglages", "Nueva partida con estos ajustes", "Новый матч с этими настройками", "以这些设置开始新对战"],
    ["Move to the map", "Auf die Karte wechseln", "Passer sur la carte", "Cambiar al mapa", "Перейти на карту", "移至该地图"],
    ["Pick", "Wählen", "Choisir", "Elegir", "Выбрать", "选择"],
    ["Start", "Starten", "Lancer", "Iniciar", "Начать", "开始"],
    // Lines and notices.
    ["Pick a House with the arrow keys, then who plays it.", "Wähle mit den Pfeiltasten ein Haus, dann wer es spielt.", "Choisissez une maison avec les flèches, puis qui la joue.", "Elige una casa con las flechas y luego quién la juega.", "Выберите дом стрелками, затем кто им играет.", "用方向键选择阵营，再选择由谁操控。"],
    ["Changes the running match at once, for every player.", "Ändert das laufende Match sofort, für alle Spieler.", "Modifie la partie en cours tout de suite, pour tous les joueurs.", "Cambia la partida en curso al instante, para todos los jugadores.", "Сразу меняет текущий матч для всех игроков.", "立即更改当前对战，对所有玩家生效。"],
    ["A new map: every House rebuilds its base near its start, units by the base.", "Neue Karte: Jedes Haus baut seine Basis nahe seinem Start neu auf, Einheiten bei der Basis.", "Nouvelle carte : chaque maison rebâtit sa base près de son départ, les unités à côté.", "Mapa nuevo: cada casa reconstruye su base cerca de su inicio, las unidades junto a ella.", "Новая карта: каждый дом отстраивает базу у своего старта, юниты рядом с базой.", "新地图：每个阵营在起点附近重建基地，部队位于基地旁。"],
    ["Looking for games ...", "Suche Spiele ...", "Recherche de jeux ...", "Buscando juegos ...", "Поиск игр ...", "正在查找游戏……"],
    ["No other game all players can play.", "Kein anderes Spiel, das alle Spieler spielen können.", "Aucun autre jeu jouable par tous les joueurs.", "No hay otro juego que todos puedan jugar.", "Нет другой игры, доступной всем игрокам.", "没有所有玩家都能玩的其他游戏。"],
    ["No match running.", "Kein Match läuft.", "Aucune partie en cours.", "No hay partida en curso.", "Матч не идёт.", "没有进行中的对战。"],
    ["Online: the next online match uses these settings.", "Online: Das nächste Online-Match nutzt diese Einstellungen.", "En ligne : la prochaine partie en ligne utilisera ces réglages.", "En línea: la próxima partida en línea usará estos ajustes.", "Онлайн: следующий онлайн-матч будет с этими настройками.", "在线：下一场在线对战将使用这些设置。"],
    ["Pick another map with Left/Right first.", "Wähle zuerst mit Links/Rechts eine andere Karte.", "Choisissez d'abord une autre carte avec Gauche/Droite.", "Elige antes otro mapa con Izquierda/Derecha.", "Сначала выберите другую карту стрелками влево/вправо.", "请先用左/右键选择另一张地图。"],
    ["installs first", "wird zuerst installiert", "s'installe d'abord", "se instala primero", "сначала установится", "需先安装"],
    // Change mode rows.
    ["Map", "Karte", "Carte", "Mapa", "Карта", "地图"],
    ["Game mode", "Spielmodus", "Mode de jeu", "Modo de juego", "Режим игры", "游戏模式"],
    ["AI opponents", "KI-Gegner", "Adversaires IA", "Rivales IA", "Противники ИИ", "AI 对手"],
    ["AI difficulty", "KI-Stärke", "Difficulté de l'IA", "Dificultad de la IA", "Сложность ИИ", "AI 难度"],
    ["Starting money", "Startgeld", "Argent de départ", "Dinero inicial", "Стартовые деньги", "初始资金"],
    ["Game speed", "Spielgeschwindigkeit", "Vitesse du jeu", "Velocidad del juego", "Скорость игры", "游戏速度"],
    ["Your side", "Deine Seite", "Votre camp", "Tu bando", "Ваша сторона", "你的阵营"],
    ["Players on this screen", "Spieler an diesem Bildschirm", "Joueurs sur cet écran", "Jugadores en esta pantalla", "Игроков на этом экране", "本屏幕玩家"],
    ["Splitscreen teams", "Splitscreen-Teams", "Équipes en écran partagé", "Equipos en pantalla dividida", "Команды на разделённом экране", "分屏队伍"],
    ["AI opponents online", "KI-Gegner online", "Adversaires IA en ligne", "Rivales IA en línea", "Противники ИИ онлайн", "在线 AI 对手"],
    ["Short game", "Kurzes Spiel", "Partie courte", "Partida corta", "Короткая игра", "短时游戏"],
    ["MCV repacks", "MCV wieder einpacken", "VCM repliable", "MCV replegable", "Сворачивание MCV", "基地车可收起"],
    ["Crates", "Kisten", "Caisses", "Cajas", "Ящики", "箱子"],
    ["Super weapons", "Superwaffen", "Superarmes", "Superarmas", "Супероружие", "超级武器"],
    ["Build off ally", "Bei Verbündeten bauen", "Construire chez un allié", "Construir junto a aliados", "Строить у союзника", "在盟友处建造"],
    ["Multi-engineer", "Multi-Ingenieur", "Multi-ingénieur", "Multiingeniero", "Мульти-инженер", "多工程师"],
    ["Extra crate upgrades", "Extra-Kisten-Upgrades", "Améliorations de caisse en plus", "Mejoras extra en cajas", "Доп. улучшения из ящиков", "额外箱子升级"],
    ["Upgrades for promotions", "Upgrades für Beförderungen", "Améliorations par promotion", "Mejoras por ascenso", "Улучшения за повышения", "晋升升级"],
    ["Upgrade levels per type", "Upgrade-Stufen je Typ", "Niveaux d'amélioration par type", "Niveles de mejora por tipo", "Уровни улучшений на тип", "每类升级等级"],
    ["Fire only in sight", "Nur auf Sichtbares feuern", "Tirer seulement à vue", "Disparar solo a la vista", "Огонь только по видимым", "只攻击可见目标"],
    ["Auto repair", "Auto-Reparatur", "Réparation auto", "Reparación automática", "Авторемонт", "自动修理"],
    ["Engineers dog immune", "Ingenieure hundeimmun", "Ingénieurs immunisés aux chiens", "Ingenieros inmunes a perros", "Инженеры неуязвимы для собак", "工程师免疫军犬"],
    ["YR Rebalance", "YR-Rebalance", "Rééquilibrage YR", "Reequilibrio YR", "Ребаланс YR", "YR 平衡补丁"],
    ["Ingame allying", "Bündnisse im Spiel", "Alliances en jeu", "Alianzas en partida", "Союзы в игре", "游戏内结盟"],
    ["Super weapon set", "Superwaffen-Satz", "Jeu de superarmes", "Juego de superarmas", "Набор супероружия", "超级武器组合"],
    // Values.
    ["Off", "Aus", "Non", "No", "Выкл.", "关"],
    ["On", "An", "Oui", "Sí", "Вкл.", "开"],
    ["None", "Keine", "Aucune", "Ninguna", "Нет", "无"],
    ["Fewer", "Weniger", "Moins", "Menos", "Меньше", "较少"],
    ["Normal", "Normal", "Normal", "Normal", "Обычно", "普通"],
    ["Twice as many", "Doppelt so viele", "Deux fois plus", "El doble", "Вдвое больше", "两倍"],
    ["Four times as many", "Viermal so viele", "Quatre fois plus", "El cuádruple", "Вчетверо больше", "四倍"],
    ["One of each", "Je eine", "Une de chaque", "Una de cada", "По одному", "每种一个"],
    ["Unlimited", "Unbegrenzt", "Illimité", "Ilimitado", "Без ограничений", "无限"],
    ["No", "Nein", "Non", "No", "Нет", "否"],
    ["Construction Yards", "Bauhöfe", "Chantiers de construction", "Centros de construcción", "Строительные площадки", "建造场"],
    ["Any building", "Jedes Gebäude", "Tout bâtiment", "Cualquier edificio", "Любое здание", "任意建筑"],
    ["All", "Alle", "Toutes", "Todas", "Все", "全部"],
    ["Strategic", "Strategisch", "Stratégiques", "Estratégicas", "Стратегическое", "战略"],
    ["Tactical", "Taktisch", "Tactiques", "Tácticas", "Тактическое", "战术"],
    ["Battle", "Schlacht", "Bataille", "Batalla", "Битва", "战斗"],
    ["Free for all", "Jeder gegen jeden", "Chacun pour soi", "Todos contra todos", "Каждый за себя", "混战"],
    ["Easy", "Leicht", "Facile", "Fácil", "Лёгкий", "简单"],
    ["Hard", "Schwer", "Difficile", "Difícil", "Сложный", "困难"],
    ["Brutal", "Brutal", "Brutale", "Brutal", "Жестокий", "残酷"],
    ["Brutal AI", "Brutale KI", "IA brutale", "IA brutal", "Жестокий ИИ", "残酷 AI"],
    ["Extreme AI", "Extreme KI", "IA extrême", "IA extrema", "Экстремальный ИИ", "极限 AI"],
    ["Nightmare AI", "Albtraum-KI", "IA cauchemar", "IA pesadilla", "Кошмарный ИИ", "噩梦 AI"],
    ["Random", "Zufällig", "Aléatoire", "Aleatorio", "Случайно", "随机"],
    ["Random (exact player count)", "Zufällig (genaue Spielerzahl)", "Aléatoire (nombre exact de joueurs)", "Aleatorio (jugadores exactos)", "Случайная (точно по игрокам)", "随机（玩家数恰好）"],
    ["Random (player count or more)", "Zufällig (Spielerzahl oder mehr)", "Aléatoire (joueurs ou plus)", "Aleatorio (jugadores o más)", "Случайная (игроков или больше)", "随机（玩家数或更多）"],
    ["Together against the AI", "Gemeinsam gegen die KI", "Ensemble contre l'IA", "Juntos contra la IA", "Вместе против ИИ", "一起对抗 AI"],
    ["Everyone for themselves", "Jeder für sich", "Chacun pour soi", "Cada uno por su cuenta", "Каждый сам за себя", "各自为战"],
    ["{n} (splitscreen, a controller each)", "{n} (Splitscreen, je ein Controller)", "{n} (écran partagé, une manette chacun)", "{n} (pantalla dividida, un mando cada uno)", "{n} (разделённый экран, по геймпаду)", "{n}（分屏，每人一个手柄）"],
    ["fastest", "am schnellsten", "très rapide", "máxima", "быстрее всего", "最快"],
    ["fast", "schnell", "rapide", "rápida", "быстро", "快"],
    ["normal", "normal", "normale", "normal", "обычно", "普通"],
    ["slow", "langsam", "lente", "lenta", "медленно", "慢"],
    ["({n} starts)", "({n} Starts)", "({n} départs)", "({n} inicios)", "({n} стартов)", "（{n} 个起点）"],
    ["(this map)", "(diese Karte)", "(cette carte)", "(este mapa)", "(эта карта)", "（当前地图）"],
    ["Enter: move there", "Enter: dorthin wechseln", "Entrée : y aller", "Intro: ir allí", "Enter: перейти туда", "回车：移至此处"],
    // Summary line and House tiles.
    ["Skirmish", "Gefecht", "Escarmouche", "Escaramuza", "Схватка", "遭遇战"],
    ["Online warp match", "Online-Warp-Match", "Partie warp en ligne", "Partida warp en línea", "Онлайн-матч warp", "在线跃迁对战"],
    ["Warp match", "Warp-Match", "Partie warp", "Partida warp", "Матч warp", "跃迁对战"],
    ["{ai} AI {level}", "{ai} KI {level}", "{ai} IA {level}", "{ai} IA {level}", "{ai} ИИ {level}", "{ai} 个 AI {level}"],
    ["speed {n}", "Tempo {n}", "vitesse {n}", "velocidad {n}", "скорость {n}", "速度 {n}"],
    ["You", "Du", "Vous", "Tú", "Вы", "你"],
    ["{name} (you)", "{name} (du)", "{name} (vous)", "{name} (tú)", "{name} (вы)", "{name}（你）"],
    ["Give to {name}", "An {name} geben", "Donner à {name}", "Dar a {name}", "Отдать: {name}", "交给 {name}"],
    ["Leaving", "Geht", "Part", "Saliendo", "Уходит", "离开中"],
    ["AI ({level})", "KI ({level})", "IA ({level})", "IA ({level})", "ИИ ({level})", "AI（{level}）"],
    ["{title} bot", "{title}-Bot", "Bot {title}", "Bot {title}", "Бот {title}", "{title} 机器人"],
    ["player {n}", "Spieler {n}", "joueur {n}", "jugador {n}", "игрок {n}", "玩家 {n}"],
    // The warp menu of 2026-11-17 (docs/warp-menu.md), VERA's own words; the kit has the rest.
    ["Yuri's Revenge", "Yuris Rache", "La Revanche de Yuri", "La venganza de Yuri", "Месть Юрия", "尤里的复仇"],
    ["Online", "Online", "En ligne", "En línea", "Онлайн", "在线"],
    ["Input · device", "Eingabe · Gerät", "Entrée · appareil", "Entrada · dispositivo", "Ввод · устройство", "输入 · 设备"],
    ["Player", "Spieler", "Joueur", "Jugador", "Игрок", "玩家"],
    ["Figure in the game", "Figur im Spiel", "Personnage dans le jeu", "Figura en el juego", "Фигура в игре", "游戏中的角色"],
    ["{n} of {max} figures · {d} devices", "{n} von {max} Figuren · {d} Geräte", "{n} sur {max} personnages · {d} appareils", "{n} de {max} figuras · {d} dispositivos", "{n} из {max} фигур · устройств: {d}", "{n}/{max} 个角色 · {d} 台设备"],
    ["{n} of {max} figures · 1 device", "{n} von {max} Figuren · 1 Gerät", "{n} sur {max} personnages · 1 appareil", "{n} de {max} figuras · 1 dispositivo", "{n} из {max} фигур · 1 устройство", "{n}/{max} 个角色 · 1 台设备"],
    ["Applies at once to the running match.", "Gilt sofort für die laufende Partie.", "S'applique tout de suite à la partie en cours.", "Se aplica al momento a la partida en curso.", "Действует сразу в текущем матче.", "立即对当前对局生效。"],
    ["up to {n} players", "bis {n} Spieler", "jusqu'à {n} joueurs", "hasta {n} jugadores", "до {n} игроков", "最多 {n} 名玩家"],
    ["Press Start on a controller or tap here", "Start auf einem Controller drücken oder hier antippen", "Appuyez sur Start sur une manette ou touchez ici", "Pulsa Start en un mando o toca aquí", "Нажмите Start на геймпаде или коснитесь здесь", "在手柄上按 Start 或点按此处"],
    ["Keyboard + mouse", "Tastatur + Maus", "Clavier + souris", "Teclado + ratón", "Клавиатура + мышь", "键盘 + 鼠标"],
    ["Laptop (here)", "Laptop (hier)", "Portable (ici)", "Portátil (aquí)", "Ноутбук (здесь)", "笔记本（此处）"],
    ["{name}'s device", "Gerät von {name}", "Appareil de {name}", "Dispositivo de {name}", "Устройство {name}", "{name} 的设备"],
    ["Controller {n}", "Controller {n}", "Manette {n}", "Mando {n}", "Геймпад {n}", "手柄 {n}"],
    ["Warpzone account", "Warpzone-Konto", "Compte Warpzone", "Cuenta Warpzone", "Аккаунт Warpzone", "Warpzone 账户"],
    ["no account · nothing is saved", "ohne Konto · nichts wird gespeichert", "sans compte · rien n'est enregistré", "sin cuenta · no se guarda nada", "без аккаунта · ничего не сохраняется", "无账户 · 不会保存"],
    ["like all AI", "wie alle KI", "comme toutes les IA", "como todas las IA", "как все ИИ", "与所有 AI 相同"],
    ["own strength", "eigene Stärke", "force propre", "fuerza propia", "своя сила", "单独强度"],
    ["take over", "übernehmen", "prendre la main", "tomar el control", "взять управление", "接管"],
    ["stands still", "steht still", "reste immobile", "se queda quieta", "стоит на месте", "原地不动"],
    ["AI takes over soon", "KI übernimmt gleich", "l'IA prend bientôt la main", "la IA toma el control pronto", "скоро управляет ИИ", "AI 即将接管"],
    ["who controls?", "wer steuert?", "qui contrôle ?", "¿quién controla?", "кто управляет?", "谁来控制？"],
    ["account, new account or guest", "Konto, neues Konto oder Gast", "compte, nouveau compte ou invité", "cuenta, cuenta nueva o invitado", "аккаунт, новый аккаунт или гость", "账户、新账户或访客"],
    ["Everything applies at once, mid-game, without a restart. A map change saves automatically first. Up/down chooses, left/right changes, A shows every value as a list or opens a submenu.", "Alles gilt sofort, mitten im Spiel, ohne Neustart. Ein Kartenwechsel speichert vorher automatisch. Hoch/runter wählt, links/rechts ändert, A zeigt alle Werte als Liste oder öffnet ein Untermenü.", "Tout s'applique tout de suite, en pleine partie, sans redémarrer. Un changement de carte sauvegarde d'abord automatiquement. Haut/bas choisit, gauche/droite change, A montre toutes les valeurs en liste ou ouvre un sous-menu.", "Todo se aplica al momento, en plena partida, sin reiniciar. Un cambio de mapa guarda antes automáticamente. Arriba/abajo elige, izquierda/derecha cambia, A muestra todos los valores en una lista o abre un submenú.", "Всё действует сразу, посреди игры, без перезапуска. Смена карты сначала сохраняет игру. Вверх/вниз — выбор, влево/вправо — изменение, A показывает все значения списком или открывает подменю.", "所有更改立即生效，游戏中无需重启。更换地图前会自动保存。上/下选择，左/右更改，A 以列表显示所有值或打开子菜单。"],
    ["Submenu", "Untermenü", "Sous-menu", "Submenú", "Подменю", "子菜单"],
    ["optionally also per player", "optional auch pro Spieler", "en option aussi par joueur", "opcional también por jugador", "по желанию и для каждого игрока", "也可按玩家单独设置"],
    ["{n} differ", "{n} abweichend", "{n} différent", "{n} distintos", "отличаются: {n}", "{n} 个不同"],
    ["Applies from the next restart.", "Gilt ab dem nächsten Neustart.", "S'applique à partir du prochain redémarrage.", "Se aplica a partir del próximo reinicio.", "Действует со следующего перезапуска.", "从下次重新开始起生效。"],
    ["Changes at once. The game saves first; buildings are rebuilt in their old layout (moved only as far as needed), units, money and upgrades come along.", "Wechselt sofort. Vorher wird automatisch gespeichert; Gebäude werden im alten Layout wieder aufgebaut (nur so weit verschoben wie nötig), Einheiten, Geld und Upgrades kommen mit.", "Change tout de suite. Le jeu sauvegarde d'abord ; les bâtiments sont reconstruits dans leur ancienne disposition (déplacés juste ce qu'il faut), unités, argent et améliorations suivent.", "Cambia al momento. Antes se guarda automáticamente; los edificios se reconstruyen con su disposición anterior (movidos solo lo necesario), unidades, dinero y mejoras se conservan.", "Меняется сразу. Сначала игра сохраняется; здания отстраиваются в прежней расстановке (сдвигаются лишь насколько нужно), юниты, деньги и улучшения переносятся.", "立即更换。游戏会先自动保存；建筑按原布局重建（仅在必要时移动），单位、资金和升级都会保留。"],
    ["The same for everybody.", "Für alle gleich.", "Identique pour tous.", "Igual para todos.", "Одинаково для всех.", "所有人相同。"],
    ["CnCNet options", "CnCNet-Optionen", "Options CnCNet", "Opciones de CnCNet", "Параметры CnCNet", "CnCNet 选项"],
    ["Skip ahead", "Vorspulen", "Avancer", "Avanzar", "Перемотка", "快进"],
    ["Only while no player plays a House.", "Nur solange kein Spieler ein Haus spielt.", "Seulement tant qu'aucun joueur ne joue une maison.", "Solo mientras ningún jugador juegue una casa.", "Только пока ни один игрок не играет за дом.", "仅当没有玩家操控阵营时。"],
    ["1 minute", "1 Minute", "1 minute", "1 minuto", "1 минута", "1 分钟"],
    ["5 minutes", "5 Minuten", "5 minutes", "5 minutos", "5 минут", "5 分钟"],
    ["Country", "Land", "Pays", "País", "Страна", "国家"],
    ["Campaign", "Kampagne", "Campagne", "Campaña", "Кампания", "战役"],
    ["Last used game settings", "Zuletzt benutzte Spieleinstellungen", "Derniers réglages de partie utilisés", "Últimos ajustes de partida usados", "Последние настройки игры", "最近使用的游戏设置"],
    ["Save the current game", "Aktuelles Spiel speichern", "Sauvegarder la partie en cours", "Guardar la partida actual", "Сохранить текущую игру", "保存当前游戏"],
    ["Save", "Speichern", "Sauvegarder", "Guardar", "Сохранить", "保存"],
    ["Saved games", "Gespeicherte Stände", "Parties sauvegardées", "Partidas guardadas", "Сохранённые игры", "已保存的游戏"],
    ["Saved", "Gespeichert", "Sauvegardé", "Guardado", "Сохранено", "已保存"],
    ["Nothing saved yet.", "Noch nichts gespeichert.", "Rien de sauvegardé pour l'instant.", "Aún no hay nada guardado.", "Пока ничего не сохранено.", "尚未保存任何内容。"],
    ["The name is optional – without one the save is called as suggested in grey above.", "Name ist freiwillig – ohne Namen heißt der Stand wie oben grau vorgeschlagen.", "Le nom est facultatif – sans nom, la sauvegarde s'appelle comme proposé en gris ci-dessus.", "El nombre es opcional: sin nombre, la partida se llama como se sugiere en gris arriba.", "Имя необязательно — без него сохранение называется так, как предложено серым выше.", "名称可选——不填写时，存档使用上方灰色的建议名称。"],
    ["That save cannot be read", "Dieser Stand kann nicht gelesen werden", "Cette sauvegarde est illisible", "No se puede leer esa partida", "Это сохранение не читается", "无法读取该存档"],
    ["today", "heute", "aujourd'hui", "hoy", "сегодня", "今天"],
    ["Mon", "Mo.", "lun.", "lun.", "пн", "周一"],
    ["Tue", "Di.", "mar.", "mar.", "вт", "周二"],
    ["Wed", "Mi.", "mer.", "mié.", "ср", "周三"],
    ["Thu", "Do.", "jeu.", "jue.", "чт", "周四"],
    ["Fri", "Fr.", "ven.", "vie.", "пт", "周五"],
    ["Sat", "Sa.", "sam.", "sáb.", "сб", "周六"],
    ["Sun", "So.", "dim.", "dom.", "вс", "周日"],
    ["{p} players + {a} AI", "{p} Spieler + {a} KI", "{p} joueurs + {a} IA", "{p} jugadores + {a} IA", "игроков: {p} + ИИ: {a}", "{p} 名玩家 + {a} 个 AI"],
    ["{p} players", "{p} Spieler", "{p} joueurs", "{p} jugadores", "игроков: {p}", "{p} 名玩家"],
    ["Only games all {n} ({names}) can play together. Everybody switches along.", "Nur Spiele, die alle {n} ({names}) gemeinsam spielen können. Alle wechseln mit.", "Seulement les jeux que les {n} ({names}) peuvent jouer ensemble. Tout le monde change avec.", "Solo juegos que los {n} ({names}) pueden jugar juntos. Todos cambian a la vez.", "Только игры, в которые все {n} ({names}) могут играть вместе. Все переходят вместе.", "仅显示全部 {n} 人（{names}）可以一起玩的游戏。所有人一起切换。"],
    ["No other game fits this round.", "Kein anderes Spiel passt für diese Runde.", "Aucun autre jeu ne convient à cette partie.", "Ningún otro juego encaja en esta ronda.", "Другие игры для этого состава не подходят.", "没有其他适合本局的游戏。"],
    ["Everybody sets up with their own controller", "Jeder stellt mit seinem Controller ein", "Chacun règle avec sa manette", "Cada uno ajusta con su mando", "Каждый настраивает своим геймпадом", "每人用自己的手柄设置"],
    ["All done.", "Alle fertig.", "Tout le monde a fini.", "Todos listos.", "Все готовы.", "全部完成。"],
    ["Seat", "Platz", "Place", "Puesto", "Место", "席位"],
    ["Seat {n}", "Platz {n}", "Place {n}", "Puesto {n}", "Место {n}", "席位 {n}"],
    ["Figure", "Figur", "Personnage", "Figura", "Фигура", "角色"],
    ["own value", "eigener Wert", "valeur propre", "valor propio", "своё значение", "单独值"],
    ["taken", "vergeben", "pris", "ocupado", "занято", "已占用"],
    ["A takes it · B cancels", "A übernimmt · B bricht ab", "A valide · B annule", "A acepta · B cancela", "A — принять · B — отмена", "A 确定 · B 取消"],
    ["Main account · progress", "Hauptkonto · Spielstand", "Compte principal · progression", "Cuenta principal · progreso", "Основной аккаунт · прогресс", "主账户 · 进度"],
    ["{n} figures", "{n} Figuren", "{n} personnages", "{n} figuras", "фигур: {n}", "{n} 个角色"],
    ["main input", "Haupteingabe", "entrée principale", "entrada principal", "основной ввод", "主输入"],
    ["ALLIED", "ALLIIERT", "ALLIÉS", "ALIADOS", "СОЮЗ", "盟军"],
    ["SOVIET", "SOWJET", "SOVIET", "SOVIÉT", "СОВЕТ", "苏军"],
    ["YURI", "YURI", "YURI", "YURI", "ЮРИЙ", "尤里"],
    ["Space", "Leerzeichen", "Espace", "Espacio", "Пробел", "空格"],
    ["Done", "Fertig", "Terminé", "Listo", "Готово", "完成"],
    ["Every controller here plays the same House: VERA runs one player per window", "Alle Controller hier spielen dasselbe Haus: VERA führt einen Spieler pro Fenster", "Toutes les manettes ici jouent la même maison : VERA gère un joueur par fenêtre", "Todos los mandos aquí juegan la misma casa: VERA ejecuta un jugador por ventana", "Все геймпады здесь играют за один дом: VERA ведёт одного игрока на окно", "这里的所有手柄操控同一阵营：VERA 每个窗口只运行一名玩家"],
    ["The country changes from the next match: a running base cannot change sides", "Das Land wechselt ab der nächsten Partie: eine laufende Basis kann die Seite nicht wechseln", "Le pays change à partir de la prochaine partie : une base en cours ne peut pas changer de camp", "El país cambia desde la próxima partida: una base en marcha no puede cambiar de bando", "Страна сменится со следующего матча: работающая база не может сменить сторону", "国家从下一局起更换：进行中的基地无法更换阵营"],
    ["A random map is drawn at the next restart", "Eine Zufallskarte wird beim nächsten Neustart gezogen", "Une carte aléatoire est tirée au prochain redémarrage", "Se sortea un mapa aleatorio en el próximo reinicio", "Случайная карта выбирается при следующем перезапуске", "下次重新开始时随机抽取地图"],
    ["Saves and settings", "Spielstände und Einstellungen", "Sauvegardes et réglages", "Partidas y ajustes", "Сохранения и настройки", "存档与设置"],
    ["The main account is the one VERA was started with; start VERA as the other account to switch", "Hauptkonto ist das Konto, mit dem VERA gestartet wurde; zum Wechseln VERA als das andere Konto starten", "Le compte principal est celui avec lequel VERA a été lancé ; pour changer, lancez VERA avec l'autre compte", "La cuenta principal es la que inició VERA; para cambiar, inicia VERA con la otra cuenta", "Основной аккаунт — тот, с которым запущена VERA; чтобы сменить, запустите VERA под другим аккаунтом", "主账户是启动 VERA 时使用的账户；要切换，请用另一个账户启动 VERA"],
    ["Invite online from the Warpzone launcher: VERA joins the room's next match", "Online einladen im Warpzone-Launcher: VERA kommt in die nächste Partie des Raums", "Invitez en ligne depuis le lanceur Warpzone : VERA rejoint la prochaine partie du salon", "Invita en línea desde el lanzador Warpzone: VERA se une a la próxima partida de la sala", "Приглашайте онлайн из лаунчера Warpzone: VERA присоединится к следующему матчу комнаты", "请在 Warpzone 启动器中在线邀请：VERA 会加入房间的下一局"],
    ["Remap {input}", "{input} neu zuordnen", "Réassigner {input}", "Reasignar {input}", "Переназначить {input}", "重新映射 {input}"],
    ["Remap {input}: press each button as asked", "{input} neu zuordnen: jeden Knopf drücken, wie gefragt", "Réassigner {input} : appuyez sur chaque bouton demandé", "Reasignar {input}: pulsa cada botón según se pida", "Переназначить {input}: нажимайте кнопки по запросу", "重新映射 {input}：按提示依次按下按钮"],
    ["Who plays?", "Wer spielt?", "Qui joue ?", "¿Quién juega?", "Кто играет?", "谁来玩？"],
    ["Game start", "Spielstart", "Début de partie", "Inicio de partida", "Начало игры", "游戏开始"],
    ["New controller", "Neuer Controller", "Nouvelle manette", "Mando nuevo", "Новый геймпад", "新手柄"],
    ["Guest", "Gast", "Invité", "Invitado", "Гость", "访客"],
    ["typing link code …", "tippt Link-Code …", "tape le code de liaison …", "escribe el código …", "вводит код …", "正在输入链接码 …"],
    ["typing a name …", "tippt Namen …", "tape un nom …", "escribe un nombre …", "вводит имя …", "正在输入名字 …"],
    ["{name} · before", "{name} · bisher", "{name} · avant", "{name} · antes", "{name} · раньше", "{name} · 之前"],
    ["not playing", "spielt nicht mit", "ne joue pas", "no juega", "не играет", "不参加"],
    ["choosing …", "wählt noch …", "choisit …", "elige …", "выбирает …", "选择中 …"],
    ["Everybody chose · starting in {n} …", "Alle haben gewählt · los in {n} …", "Tout le monde a choisi · départ dans {n} …", "Todos han elegido · empieza en {n} …", "Все выбрали · старт через {n} …", "所有人已选择 · {n} 秒后开始 …"],
    ["now", "sofort", "maintenant", "ya", "сейчас", "立即"],
    ["{who} goes on typing in the list ·", "{who} tippt in der Liste weiter ·", "{who} continue à taper dans la liste ·", "{who} sigue escribiendo en la lista ·", "{who} продолжает ввод в списке ·", "{who} 在列表中继续输入 ·"],
    ["Everybody presses the button of their name", "Jeder drückt den Knopf seines Namens", "Chacun appuie sur le bouton de son nom", "Cada uno pulsa el botón de su nombre", "Каждый нажимает кнопку своего имени", "每人按下自己名字对应的按钮"],
    ["List", "Liste", "Liste", "Lista", "Список", "列表"],
    ["List: all accounts, new account, guest, link code", "Liste: alle Konten, neues Konto, Gast, Link-Code", "Liste : tous les comptes, nouveau compte, invité, code de liaison", "Lista: todas las cuentas, cuenta nueva, invitado, código", "Список: все аккаунты, новый аккаунт, гость, код привязки", "列表：所有账户、新账户、访客、链接码"],
    ["Go", "Los", "Go", "Ya", "Старт", "开始"],
    ["Go · without a choice not playing", "Los · ohne Wahl spielt nicht mit", "Go · sans choix, ne joue pas", "Ya · sin elegir no juega", "Старт · без выбора не играет", "开始 · 未选择则不参加"],
    ["Key", "Taste", "Touche", "Tecla", "Клавиша", "按键"],
    ["type", "tippen", "taper", "escribir", "ввод", "输入"],
    ["delete", "löschen", "effacer", "borrar", "удалить", "删除"],
    ["cancel", "abbrechen", "annuler", "cancelar", "отмена", "取消"],
    ["done", "fertig", "terminé", "listo", "готово", "完成"],
    ["Controller", "Controller", "Manette", "Mando", "Геймпад", "手柄"],
    ["/ stick move", "/ Stick bewegen", "/ stick déplacer", "/ stick mover", "/ стик — двигать", "/ 摇杆移动"],
    ["choose", "wählen", "choisir", "elegir", "выбрать", "选择"],
    ["back to the controller", "zurück zum Controller", "retour à la manette", "volver al mando", "назад к геймпаду", "返回手柄"],
    ["New account", "Neues Konto", "Nouveau compte", "Cuenta nueva", "Новый аккаунт", "新账户"],
    ["Play as a guest", "Als Gast spielen", "Jouer en invité", "Jugar como invitado", "Играть как гость", "以访客身份游玩"],
    ["Enter link code", "Link-Code eingeben", "Saisir le code de liaison", "Introducir código", "Ввести код привязки", "输入链接码"],
    ["Not playing", "Spielt nicht mit", "Ne joue pas", "No juega", "Не играет", "不参加"],
    ["Remap buttons", "Tasten neu zuordnen", "Réassigner les boutons", "Reasignar botones", "Переназначить кнопки", "重新映射按钮"],
    ["Link code", "Link-Code", "Code de liaison", "Código", "Код привязки", "链接码"],
    ["Name", "Name", "Nom", "Nombre", "Имя", "名字"],
    ["Link code: in the Warpzone app \"Account › Connect device\" · checked as soon as it has 6 characters", "Link-Code: in der Warpzone-App „Konto › Gerät verbinden“ · nach 6 Zeichen wird er sofort geprüft", "Code de liaison : dans l'app Warpzone « Compte › Connecter un appareil » · vérifié dès 6 caractères", "Código: en la app Warpzone «Cuenta › Conectar dispositivo» · se comprueba al tener 6 caracteres", "Код привязки: в приложении Warpzone «Аккаунт › Подключить устройство» · проверяется после 6 символов", "链接码：在 Warpzone 应用“账户 › 连接设备”中获取 · 输满 6 个字符后立即验证"],
    ["{account} moved to {to} · {from} has nobody", "{account} ist zu {to} gewechselt · {from} hat niemanden", "{account} est passé à {to} · {from} n'a personne", "{account} pasó a {to} · {from} no tiene a nadie", "{account} перешёл к {to} · у {from} никого", "{account} 已换到 {to} · {from} 无人使用"],
    ["{button} is free · create a new account under ⧉ List", "{button} ist frei · ein neues Konto legst du unter ⧉ Liste an", "{button} est libre · créez un nouveau compte via ⧉ Liste", "{button} está libre · crea una cuenta nueva en ⧉ Lista", "{button} свободна · новый аккаунт создаётся в ⧉ Список", "{button} 空闲 · 在 ⧉ 列表 中创建新账户"],
    ["{name} exists already · just choose it in the list", "{name} gibt es schon · einfach in der Liste wählen", "{name} existe déjà · choisissez-le dans la liste", "{name} ya existe · elígelo en la lista", "{name} уже есть · выберите в списке", "{name} 已存在 · 直接在列表中选择"],
    ["The link code has 6 characters", "Der Link-Code hat 6 Zeichen", "Le code de liaison a 6 caractères", "El código tiene 6 caracteres", "В коде привязки 6 символов", "链接码为 6 个字符"],
    ["{input} has no buttons to remap", "{input} hat keine Knöpfe zum Zuordnen", "{input} n'a pas de boutons à réassigner", "{input} no tiene botones que reasignar", "У {input} нет кнопок для переназначения", "{input} 没有可映射的按钮"],
    ["New account {name} · button {b}", "Neues Konto {name} · Knopf {b}", "Nouveau compte {name} · bouton {b}", "Cuenta nueva {name} · botón {b}", "Новый аккаунт {name} · кнопка {b}", "新账户 {name} · 按钮 {b}"],
    ["New account {name} · in the list only", "Neues Konto {name} · nur in der Liste", "Nouveau compte {name} · seulement dans la liste", "Cuenta nueva {name} · solo en la lista", "Новый аккаунт {name} · только в списке", "新账户 {name} · 仅在列表中"],
    ["Could not create {name}", "{name} konnte nicht angelegt werden", "Impossible de créer {name}", "No se pudo crear {name}", "Не удалось создать {name}", "无法创建 {name}"],
    ["Code {code} ✓ · {name}'s account is on this device now", "Code {code} ✓ · das Konto von {name} ist jetzt auf diesem Gerät", "Code {code} ✓ · le compte de {name} est maintenant sur cet appareil", "Código {code} ✓ · la cuenta de {name} ya está en este dispositivo", "Код {code} ✓ · аккаунт {name} теперь на этом устройстве", "代码 {code} ✓ · {name} 的账户已在此设备上"],
    ["Code {code} did not work: {why}", "Code {code} ging nicht: {why}", "Le code {code} n'a pas marché : {why}", "El código {code} no funcionó: {why}", "Код {code} не сработал: {why}", "代码 {code} 无效：{why}"],
    ["Off we go · {who} · remembered", "Los geht’s · {who} · gemerkt", "C'est parti · {who} · mémorisé", "¡Vamos! · {who} · recordado", "Поехали · {who} · запомнено", "开始 · {who} · 已记住"],
    ["nobody", "niemand", "personne", "nadie", "никто", "无人"],
    ["Gold", "Gelb", "Jaune", "Amarillo", "Жёлтый", "黄色"],
    ["Red", "Rot", "Rouge", "Rojo", "Красный", "红色"],
    ["Blue", "Blau", "Bleu", "Azul", "Синий", "蓝色"],
    ["Green", "Grün", "Vert", "Verde", "Зелёный", "绿色"],
    ["Orange", "Orange", "Orange", "Naranja", "Оранжевый", "橙色"],
    ["Sky blue", "Türkis", "Bleu ciel", "Celeste", "Голубой", "天蓝色"],
    ["Purple", "Lila", "Violet", "Morado", "Фиолетовый", "紫色"],
    ["Pink", "Rosa", "Rose", "Rosa", "Розовый", "粉色"],
    // Ranked ladder, archon mode, achievements (`results`).
    ["Players share Houses", "Spieler teilen Häuser", "Joueurs partageant une maison", "Jugadores comparten casas", "Игроки делят дома", "玩家共享阵营"],
    ["Archon mode: several players command one House, its money and production together. Used by the next online match.", "Archon-Modus: mehrere Spieler führen ein Haus gemeinsam, mit seinem Geld und seiner Produktion. Gilt für das nächste Online-Spiel.", "Mode archonte : plusieurs joueurs commandent ensemble une maison, son argent et sa production. Pour la prochaine partie en ligne.", "Modo arconte: varios jugadores dirigen juntos una casa, su dinero y su producción. Para la próxima partida en línea.", "Режим архонта: несколько игроков вместе управляют одним домом, его деньгами и производством. Для следующей сетевой игры.", "执政官模式：多名玩家共同指挥一个阵营，共享资金和生产。用于下一场在线对局。"],
    ["All players", "Alle Spieler", "Tous les joueurs", "Todos los jugadores", "Все игроки", "所有玩家"],
    ["Pairs", "Paare", "Par deux", "Parejas", "Пары", "两人一组"],
    ["Ranked 1v1", "Ranglisten-1v1", "1v1 classé", "1v1 clasificatorio", "Рейтинговый 1 на 1", "排位 1v1"],
    ["Find an opponent on the Warpzone ladder. The result counts for both players' rating.", "Sucht einen Gegner auf der Warpzone-Rangliste. Das Ergebnis zählt für die Wertung beider Spieler.", "Trouve un adversaire sur le classement Warpzone. Le résultat compte pour le classement des deux joueurs.", "Busca un rival en la clasificación de Warpzone. El resultado cuenta para la puntuación de ambos.", "Поиск соперника в рейтинге Warpzone. Результат учитывается в рейтинге обоих игроков.", "在 Warpzone 天梯上寻找对手。结果计入双方积分。"],
    ["Find a match", "Spiel suchen", "Chercher une partie", "Buscar partida", "Найти игру", "寻找对局"],
    ["Ranked 1v1: looking for an opponent ...", "Ranglisten-1v1: suche Gegner ...", "1v1 classé : recherche d'un adversaire ...", "1v1 clasificatorio: buscando rival ...", "Рейтинговый 1 на 1: поиск соперника ...", "排位 1v1：正在寻找对手 ..."],
    ["Ranked 1v1: in the queue ({n} waiting) ...", "Ranglisten-1v1: in der Warteschlange ({n} warten) ...", "1v1 classé : en file d'attente ({n} en attente) ...", "1v1 clasificatorio: en cola ({n} esperando) ...", "Рейтинговый 1 на 1: в очереди (ждут: {n}) ...", "排位 1v1：排队中（{n} 人等待）..."],
    ["Ranked 1v1: opponent found, joining ...", "Ranglisten-1v1: Gegner gefunden, verbinde ...", "1v1 classé : adversaire trouvé, connexion ...", "1v1 clasificatorio: rival encontrado, conectando ...", "Рейтинговый 1 на 1: соперник найден, подключение ...", "排位 1v1：已找到对手，正在加入 ..."],
    ["Left the ranked queue", "Ranglisten-Warteschlange verlassen", "File classée quittée", "Has salido de la cola clasificatoria", "Вы вышли из рейтинговой очереди", "已退出排位队列"],
    ["Ranked 1v1 needs the Warpzone client", "Ranglisten-1v1 braucht den Warpzone-Client", "Le 1v1 classé nécessite le client Warpzone", "El 1v1 clasificatorio necesita el cliente de Warpzone", "Для рейтингового 1 на 1 нужен клиент Warpzone", "排位 1v1 需要 Warpzone 客户端"],
    ["Already online: ranked 1v1 starts from an offline match", "Schon online: Ranglisten-1v1 startet aus einem Offline-Spiel", "Déjà en ligne : le 1v1 classé se lance depuis une partie hors ligne", "Ya en línea: el 1v1 clasificatorio empieza desde una partida sin conexión", "Уже онлайн: рейтинговый 1 на 1 запускается из офлайн-игры", "已在线：排位 1v1 需从离线对局开始"],
    ["Achievement: {name}", "Erfolg: {name}", "Succès : {name}", "Logro: {name}", "Достижение: {name}", "成就：{name}"],
    ["Brutal beaten", "Brutal besiegt", "Brutal vaincu", "Brutal derrotado", "Жестокий побеждён", "击败残酷 AI"],
    ["Allied victory", "Sieg der Alliierten", "Victoire alliée", "Victoria aliada", "Победа Союзников", "盟军胜利"],
    ["Soviet victory", "Sieg der Sowjets", "Victoire soviétique", "Victoria soviética", "Победа Советов", "苏军胜利"],
    ["Yuri's victory", "Yuris Sieg", "Victoire de Yuri", "Victoria de Yuri", "Победа Юрия", "尤里胜利"],
    ["Back in time", "Zurück in der Zeit", "Retour dans le temps", "De vuelta en el tiempo", "Назад во времени", "回到过去"],
    ["Allied campaign", "Alliierte Kampagne", "Campagne alliée", "Campaña aliada", "Кампания Союзников", "盟军战役"],
    ["First strike", "Erstschlag", "Première frappe", "Primer golpe", "Первый удар", "先发制人"],
    ["Soviet campaign", "Sowjetische Kampagne", "Campagne soviétique", "Campaña soviética", "Кампания Советов", "苏军战役"],
    ["Ranked winner", "Ranglistensieg", "Victoire classée", "Victoria clasificatoria", "Рейтинговая победа", "排位胜者"],
    ["Shared command", "Gemeinsames Kommando", "Commandement partagé", "Mando compartido", "Общее командование", "共同指挥"],
];

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_translated_once_with_its_values() {
        let mut seen = std::collections::HashSet::new();
        for row in TEXTS {
            assert!(seen.insert(row[0]), "{} twice", row[0]);
            let names = |s: &str| {
                let mut v: Vec<String> = s
                    .split('{')
                    .skip(1)
                    .filter_map(|p| p.split_once('}').map(|(n, _)| n.to_owned()))
                    .collect();
                v.sort();
                v
            };
            for text in &row[1..] {
                assert!(!text.is_empty(), "{} has an empty translation", row[0]);
                assert_eq!(names(row[0]), names(text), "{text}");
            }
        }
    }

    #[test]
    fn unknown_text_shows_as_it_is() {
        assert_eq!(t("Some map name"), "Some map name");
        assert_eq!(
            tf("Give to {name}", &[("name", &"Ada")]).contains("Ada"),
            true
        );
    }
}
