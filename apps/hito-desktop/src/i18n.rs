//! Interface text in English, Spanish and the other languages of the Nodalia suite.
//!
//! The source is written in English, through [`tr`]; Spanish comes from [`SPANISH`] and every other
//! language from `i18n/<code>.tsv` (English, a tab, the translation). Tests read every `tr("…")` in
//! `src/` and fail when one has no Spanish entry or a catalog lacks it, so a new string cannot ship
//! untranslated. Text with a value in it uses `{}` placeholders filled by [`trf`].

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lang {
    Es,
    En,
    Ar,
    Bg,
    Bs,
    Cs,
    Da,
    De,
    Fi,
    Fr,
    He,
    Hu,
    Id,
    It,
    Ja,
    Ka,
    Ko,
    Nb,
    Nl,
    Pl,
    PtBr,
    Ro,
    Ru,
    Sr,
    Sv,
    Tr,
    Uk,
    Vi,
    ZhHans,
    ZhHant,
}

impl Lang {
    /// Every language, in the order the preferences list them. The first is the initial one.
    pub const ALL: [Lang; 30] = [
        Lang::Es,
        Lang::En,
        Lang::Ar,
        Lang::Bg,
        Lang::Bs,
        Lang::Cs,
        Lang::Da,
        Lang::De,
        Lang::Fi,
        Lang::Fr,
        Lang::He,
        Lang::Hu,
        Lang::Id,
        Lang::It,
        Lang::Ja,
        Lang::Ka,
        Lang::Ko,
        Lang::Nb,
        Lang::Nl,
        Lang::Pl,
        Lang::PtBr,
        Lang::Ro,
        Lang::Ru,
        Lang::Sr,
        Lang::Sv,
        Lang::Tr,
        Lang::Uk,
        Lang::Vi,
        Lang::ZhHans,
        Lang::ZhHant,
    ];

    /// The system language when the app has it, English otherwise. macOS and Windows keep the
    /// language in their own settings (an app opened from the Dock has no `LANG`), so ask them;
    /// Linux and the BSDs say it in the environment.
    pub fn system() -> Lang {
        system_tag().map_or(Lang::En, |tag| from_tag(&tag))
    }

    /// The language's own name.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Es => "Español",
            Lang::En => "English",
            Lang::Ar => "العربية",
            Lang::Bg => "Български",
            Lang::Bs => "Bosanski",
            Lang::Cs => "Čeština",
            Lang::Da => "Dansk",
            Lang::De => "Deutsch",
            Lang::Fi => "Suomi",
            Lang::Fr => "Français",
            Lang::He => "עברית",
            Lang::Hu => "Magyar",
            Lang::Id => "Bahasa Indonesia",
            Lang::It => "Italiano",
            Lang::Ja => "日本語",
            Lang::Ka => "ქართული",
            Lang::Ko => "한국어",
            Lang::Nb => "Norsk bokmål",
            Lang::Nl => "Nederlands",
            Lang::Pl => "Polski",
            Lang::PtBr => "Português (Brasil)",
            Lang::Ro => "Română",
            Lang::Ru => "Русский",
            Lang::Sr => "Српски",
            Lang::Sv => "Svenska",
            Lang::Tr => "Türkçe",
            Lang::Uk => "Українська",
            Lang::Vi => "Tiếng Việt",
            Lang::ZhHans => "简体中文",
            Lang::ZhHant => "繁體中文",
        }
    }

    /// The code the shared Nodalia crates use (`pt-br`, `zh-hans`).
    pub fn code(self) -> &'static str {
        match self {
            Lang::Es => "es",
            Lang::En => "en",
            Lang::Ar => "ar",
            Lang::Bg => "bg",
            Lang::Bs => "bs",
            Lang::Cs => "cs",
            Lang::Da => "da",
            Lang::De => "de",
            Lang::Fi => "fi",
            Lang::Fr => "fr",
            Lang::He => "he",
            Lang::Hu => "hu",
            Lang::Id => "id",
            Lang::It => "it",
            Lang::Ja => "ja",
            Lang::Ka => "ka",
            Lang::Ko => "ko",
            Lang::Nb => "nb",
            Lang::Nl => "nl",
            Lang::Pl => "pl",
            Lang::PtBr => "pt-br",
            Lang::Ro => "ro",
            Lang::Ru => "ru",
            Lang::Sr => "sr",
            Lang::Sv => "sv",
            Lang::Tr => "tr",
            Lang::Uk => "uk",
            Lang::Vi => "vi",
            Lang::ZhHans => "zh-hans",
            Lang::ZhHant => "zh-hant",
        }
    }

    /// The catalog of a language that has one: English is the source and Spanish is [`SPANISH`].
    fn catalog_text(self) -> &'static str {
        match self {
            Lang::Es | Lang::En => "",
            Lang::Ar => include_str!("i18n/ar.tsv"),
            Lang::Bg => include_str!("i18n/bg.tsv"),
            Lang::Bs => include_str!("i18n/bs.tsv"),
            Lang::Cs => include_str!("i18n/cs.tsv"),
            Lang::Da => include_str!("i18n/da.tsv"),
            Lang::De => include_str!("i18n/de.tsv"),
            Lang::Fi => include_str!("i18n/fi.tsv"),
            Lang::Fr => include_str!("i18n/fr.tsv"),
            Lang::He => include_str!("i18n/he.tsv"),
            Lang::Hu => include_str!("i18n/hu.tsv"),
            Lang::Id => include_str!("i18n/id.tsv"),
            Lang::It => include_str!("i18n/it.tsv"),
            Lang::Ja => include_str!("i18n/ja.tsv"),
            Lang::Ka => include_str!("i18n/ka.tsv"),
            Lang::Ko => include_str!("i18n/ko.tsv"),
            Lang::Nb => include_str!("i18n/nb.tsv"),
            Lang::Nl => include_str!("i18n/nl.tsv"),
            Lang::Pl => include_str!("i18n/pl.tsv"),
            Lang::PtBr => include_str!("i18n/pt-br.tsv"),
            Lang::Ro => include_str!("i18n/ro.tsv"),
            Lang::Ru => include_str!("i18n/ru.tsv"),
            Lang::Sr => include_str!("i18n/sr.tsv"),
            Lang::Sv => include_str!("i18n/sv.tsv"),
            Lang::Tr => include_str!("i18n/tr.tsv"),
            Lang::Uk => include_str!("i18n/uk.tsv"),
            Lang::Vi => include_str!("i18n/vi.tsv"),
            Lang::ZhHans => include_str!("i18n/zh-hans.tsv"),
            Lang::ZhHant => include_str!("i18n/zh-hant.tsv"),
        }
    }
}

/// The language a locale tag (`de`, `pt_BR.UTF-8`, `zh-Hant-TW`) names; English when the app has none.
fn from_tag(tag: &str) -> Lang {
    let tag = tag.split(':').next().unwrap_or_default();
    if is_spanish(tag) {
        return Lang::Es;
    }
    let tag = tag.trim().to_ascii_lowercase();
    let mut parts = tag.split(['-', '_', '.', '@']);
    match parts.next().unwrap_or_default() {
        "ar" => Lang::Ar,
        "bg" => Lang::Bg,
        "bs" => Lang::Bs,
        "cs" => Lang::Cs,
        "da" => Lang::Da,
        "de" => Lang::De,
        "fi" => Lang::Fi,
        "fr" => Lang::Fr,
        "hu" => Lang::Hu,
        "it" => Lang::It,
        "ja" => Lang::Ja,
        "ka" => Lang::Ka,
        "ko" => Lang::Ko,
        "nl" => Lang::Nl,
        "pl" => Lang::Pl,
        "ro" => Lang::Ro,
        "ru" => Lang::Ru,
        "sr" => Lang::Sr,
        "sv" => Lang::Sv,
        "tr" => Lang::Tr,
        "uk" => Lang::Uk,
        "vi" => Lang::Vi,
        "nb" | "nn" | "no" => Lang::Nb,
        "he" | "iw" => Lang::He,
        "id" | "in" => Lang::Id,
        "pt" => Lang::PtBr,
        "zh" => {
            let rest: Vec<&str> = parts.collect();
            let has = |t: &str| rest.contains(&t);
            if has("hant") || (!has("hans") && (has("tw") || has("hk") || has("mo"))) {
                Lang::ZhHant
            } else {
                Lang::ZhHans
            }
        }
        _ => Lang::En,
    }
}

fn system_tag() -> Option<String> {
    let platform = || sys_locale::get_locale().filter(|tag| !tag.is_empty() && tag.len() <= 64);
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        return platform();
    }
    ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.is_empty())
        .or_else(platform)
}

/// Whether a locale tag (`es`, `es-ES`, `es_MX.UTF-8`, `es-419`) names Spanish.
fn is_spanish(tag: &str) -> bool {
    let tag = tag.trim().to_ascii_lowercase();
    tag.strip_prefix("es")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', '_', '.', '@']))
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    let index = Lang::ALL.iter().position(|&l| l == lang).unwrap_or(0);
    CURRENT.store(u8::try_from(index).unwrap_or(0), Ordering::Relaxed);
}

pub fn current() -> Lang {
    let index = usize::from(CURRENT.load(Ordering::Relaxed));
    Lang::ALL.get(index).copied().unwrap_or(Lang::Es)
}

/// A catalog's rows, read once.
fn catalog(lang: Lang) -> &'static HashMap<&'static str, &'static str> {
    static CATALOGS: [OnceLock<HashMap<&str, &str>>; Lang::ALL.len()] =
        [const { OnceLock::new() }; Lang::ALL.len()];
    static EMPTY: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    let index = Lang::ALL.iter().position(|&l| l == lang).unwrap_or(0);
    CATALOGS
        .get(index)
        .unwrap_or(&EMPTY)
        .get_or_init(|| rows(lang.catalog_text()))
}

fn rows(text: &'static str) -> HashMap<&'static str, &'static str> {
    text.lines().filter_map(|l| l.split_once('\t')).collect()
}

/// The text in the current language.
pub fn tr(english: &'static str) -> &'static str {
    if current() == Lang::En {
        return english;
    }
    lookup(english).unwrap_or(english)
}

/// A client-side validation failure, worded for the current language.
pub fn explain_validation(error: &hito_core::validate::ValidationError) -> String {
    use hito_core::validate::ValidationError as V;
    let name = match error.field() {
        "username" => tr("The username"),
        "display_name" => tr("The display name"),
        "password" => tr("The password"),
        "workspace_name" => tr("The workspace name"),
        "project_name" => tr("The project name"),
        "milestone_name" => tr("The milestone name"),
        "title" => tr("The title"),
        "label" => tr("The label"),
        "labels" => tr("The labels"),
        "attachments" => tr("The attachments"),
        "checklist" => tr("The checklist item"),
        "description" => tr("The description"),
        "body" => tr("The comment"),
        "name" => tr("The token name"),
        "query" => tr("The search"),
        "url" => tr("The address"),
        "secret" => tr("The secret"),
        _ => tr("The text"),
    };
    match error {
        V::Empty { .. } => trf("{} is empty", &[name]),
        V::TooLong { max, .. } => trf(
            "{} is too long (at most {} characters)",
            &[name, &max.to_string()],
        ),
        V::TooShort { min, .. } => trf(
            "{} is too short (at least {} characters)",
            &[name, &min.to_string()],
        ),
        V::BadCharacters { .. } => trf("{} contains characters that are not allowed", &[name]),
    }
}

/// A failure to write a file on this computer.
pub fn explain_io(error: &std::io::Error) -> String {
    trf("Could not save on this computer: {}", &[&error.to_string()])
}

fn lookup(english: &str) -> Option<&'static str> {
    match current() {
        Lang::En => None,
        Lang::Es => SPANISH
            .binary_search_by(|(en, _)| (*en).cmp(english))
            .ok()
            .and_then(|i| SPANISH.get(i))
            .map(|(_, es)| *es),
        other => catalog(other).get(english).copied(),
    }
}

/// What to tell a person about a failed request, in their language and in plain words. The
/// server's own message is kept when the interface is English, or when it has a translation;
/// otherwise the general sentence for its code stands in, so no English reaches a Spanish screen.
pub fn explain(error: &hito_client::ClientError) -> String {
    use hito_client::ClientError as E;
    use hito_protocol::ErrorCode as C;
    match error {
        E::Api { error, .. } => {
            if current() == Lang::En {
                return error.message.clone();
            }
            if let Some(es) = lookup(&error.message) {
                return es.to_owned();
            }
            match error.code {
                C::Forbidden => tr("You are not allowed to do that."),
                C::NotFound => tr("That no longer exists, or you cannot see it."),
                C::Unauthenticated => tr("Your session ended. Sign in again."),
                C::RateLimited => tr("Too many requests. Wait a moment and try again."),
                C::Conflict => tr("That already exists."),
                C::RegistrationClosed => tr("This server does not accept new accounts."),
                C::Invalid => tr("That is not valid."),
                _ => tr("The server failed. Try again later."),
            }
            .to_owned()
        }
        E::Network(_) => {
            tr("Cannot reach the server. Check the address and your connection.").to_owned()
        }
        E::InvalidUrl(_) => tr("The server address is not valid.").to_owned(),
        E::Decode(_) => tr(
            "The server answered something unexpected. Is it running a compatible version of Hito?",
        )
        .to_owned(),
        E::Encryption(detail) => trf("Encryption failed: {}", &[detail]),
        E::Local(detail) => trf("Could not use the file: {}", &[detail]),
    }
}

/// [`tr`] with each `{}` replaced, in order, by `args`.
pub fn trf(english: &'static str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = tr(english);
    for arg in args {
        match rest.split_once("{}") {
            Some((before, after)) => {
                out.push_str(before);
                out.push_str(arg);
                rest = after;
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// English → Spanish, sorted by the English text (the lookup is a binary search).
const SPANISH: &[(&str, &str)] = &[
    ("1 day", "1 día"),
    ("21 Dec 2026", "21 dic 2026"),
    ("30 days", "30 días"),
    ("7 days", "7 días"),
    ("A milestone was reached", "Se alcanzó un hito"),
    ("A new colleague's first weeks.", "Las primeras semanas de una nueva persona en el equipo."),
    ("A short cycle with a review at the end.", "Un ciclo corto con una revisión al final."),
    ("A task was assigned to you.", "Se te ha asignado una tarea."),
    ("A token lets another app (Ágora, a script) act as you: it sees and changes what you can. Revoke it when it is no longer needed.", "Un token deja que otra app (Ágora, un script) actúe por ti: ve y cambia lo mismo que tú. Revócalo cuando ya no haga falta."),
    ("A workspace holds your company's projects and people.", "Un espacio de trabajo reúne los proyectos y las personas de tu empresa."),
    ("API tokens", "Tokens de API"),
    ("API tokens and webhooks", "Tokens de API y webhooks"),
    ("API tokens cannot manage API tokens", "Los tokens de API no pueden gestionar tokens de API."),
    ("About Hito", "Acerca de Hito"),
    ("Accent, typefaces, icons and window controls come from the Nodalia Design Language.", "Acento, tipografías, iconos y controles de ventana vienen del Nodalia Design Language."),
    ("Account", "Cuenta"),
    ("Acme Inc.", "Acme S. L."),
    ("Active", "Activos"),
    ("Active projects", "Proyectos activos"),
    ("Activity", "Actividad"),
    ("Add a blocker", "Añadir un bloqueo"),
    ("Add a task", "Añadir una tarea"),
    ("Add an item", "Añadir un elemento"),
    ("Add details, links or notes", "Añade detalles, enlaces o notas"),
    ("Add milestone", "Añadir hito"),
    ("Add task", "Añadir tarea"),
    ("Add webhook", "Añadir webhook"),
    ("Address", "Dirección"),
    ("Admin", "Administrador"),
    ("Agenda", "Agenda"),
    ("Agree on the first goals", "Acordar los primeros objetivos"),
    ("Agree on the goals and the date", "Acordar los objetivos y la fecha"),
    ("Agree on what the role needs", "Acordar qué necesita el puesto"),
    ("All", "Todos"),
    ("An empty board.", "Un tablero vacío."),
    ("Another member's device shares them as soon as it is online. Nothing here can be read or changed until then.", "El dispositivo de otro miembro las comparte en cuanto esté conectado. Hasta entonces no se puede leer ni cambiar nada aquí."),
    ("Any assignee", "Cualquier responsable"),
    ("Any label", "Cualquier etiqueta"),
    ("Any priority", "Cualquier prioridad"),
    ("Anyone can create an account.", "Cualquiera puede crear una cuenta."),
    ("Appearance", "Apariencia"),
    ("Apr", "abr"),
    ("Archived", "Archivado"),
    ("Archived (read-only for everyone)", "Archivado (solo lectura para todos)"),
    ("Ask for a code from an authenticator app when signing in, as well as the password. Turning it on signs your other devices out.", "Pide un código de una app de autenticación al iniciar sesión, además de la contraseña. Al activarla se cierra la sesión en tus otros dispositivos."),
    ("Assign an owner to each goal", "Asignar un responsable a cada objetivo"),
    ("Assignee", "Responsable"),
    ("At least 10 characters.", "Al menos 10 caracteres."),
    ("At risk", "En riesgo"),
    ("At {} tasks a week, the {} open ones are done around {}.", "A {} tareas por semana, las {} abiertas estarán listas hacia el {}."),
    ("Attach files", "Adjuntar archivos"),
    ("Attachments ({})", "Adjuntos ({})"),
    ("Aug", "ago"),
    ("Back", "Volver"),
    ("Back to sign in", "Volver a iniciar sesión"),
    ("Before day one", "Antes del primer día"),
    ("Beta ready", "Beta lista"),
    ("Blank project", "Proyecto en blanco"),
    ("Blocked", "Bloqueada"),
    ("Blocked by", "Bloqueada por"),
    ("Blocked tasks", "Bloqueadas"),
    ("Board", "Tablero"),
    ("Board order", "Orden del tablero"),
    ("Book the venue", "Reservar el lugar"),
    ("Both apply the next time Hito opens.", "Las dos se aplican la próxima vez que se abra Hito."),
    ("Build", "Construir"),
    ("Build the first version", "Construir la primera versión"),
    ("Cancel", "Cancelar"),
    ("Cannot reach the server. Check the address and your connection.", "No se puede llegar al servidor. Revisa la dirección y tu conexión."),
    ("Change password", "Cambiar contraseña"),
    ("Changing it signs every other device out.", "Al cambiarla se cierra la sesión en los demás dispositivos."),
    ("Check for updates…", "Buscar actualizaciones…"),
    ("Check references", "Comprobar referencias"),
    ("Checklist", "Lista de comprobación"),
    ("Choose three goals", "Elegir tres objetivos"),
    ("Classical key agreement (X25519): not protected against quantum computers yet.", "Acuerdo de claves clásico (X25519): aún sin protección frente a ordenadores cuánticos."),
    ("Clear filters", "Quitar filtros"),
    ("Client project", "Proyecto de cliente"),
    ("Client review", "Revisión del cliente"),
    ("Close", "Cerrar"),
    ("Close the task or this view", "Cerrar la tarea o esta vista"),
    ("Code from your authenticator app", "Código de tu app de autenticación"),
    ("Command", "Comando"),
    ("Command palette", "Paleta de comandos"),
    ("Commands", "Comandos"),
    ("Comment", "Comentar"),
    ("Comment added", "Comentario añadido"),
    ("Comments ({})", "Comentarios ({})"),
    ("Compact layout", "Diseño compacto"),
    ("Completing the task makes the next one.", "Al completar la tarea se crea la siguiente."),
    ("Confirm the scope and budget", "Confirmar el alcance y el presupuesto"),
    ("Connected", "Conectado"),
    ("Connecting…", "Conectando…"),
    ("Continue", "Continuar"),
    ("Copied.", "Copiado."),
    ("Copy", "Copiar"),
    ("Copy code", "Copiar código"),
    ("Copy it now: it is shown only once.", "Cópialo ahora: solo se muestra una vez."),
    ("Could not save on this computer: {}", "No se pudo guardar en este equipo: {}"),
    ("Could not use the file: {}", "No se pudo usar el archivo: {}"),
    ("Create", "Crear"),
    ("Create a project first, then add its tasks.", "Crea primero un proyecto y luego añade sus tareas."),
    ("Create a workspace", "Crear un espacio de trabajo"),
    ("Create a workspace for your company, or join one with an invitation code.", "Crea un espacio de trabajo para tu empresa o únete a uno con un código de invitación."),
    ("Create account", "Crear cuenta"),
    ("Create an account", "Crear una cuenta"),
    ("Create invitation", "Crear invitación"),
    ("Create project", "Crear proyecto"),
    ("Create token", "Crear token"),
    ("Credits", "Créditos"),
    ("Current password", "Contraseña actual"),
    ("Daily check-ins", "Reuniones diarias"),
    ("Dark", "Oscuro"),
    ("Date format", "Formato de fecha"),
    ("Days", "Días"),
    ("Dec", "dic"),
    ("Define the audience and the message", "Definir el público y el mensaje"),
    ("Delete", "Eliminar"),
    ("Delete account", "Eliminar cuenta"),
    ("Delete account…", "Eliminar cuenta…"),
    ("Delete comment", "Eliminar comentario"),
    ("Delete milestone", "Eliminar hito"),
    ("Delete my account", "Eliminar mi cuenta"),
    ("Delete task", "Eliminar tarea"),
    ("Delete this milestone?", "¿Eliminar este hito?"),
    ("Delete this task?", "¿Eliminar esta tarea?"),
    ("Delete workspace", "Eliminar espacio de trabajo"),
    ("Delete workspace…", "Eliminar espacio de trabajo…"),
    ("Delivery", "Entrega"),
    ("Demo", "Demostración"),
    ("Description", "Descripción"),
    ("Design", "Diseño"),
    ("Design the main pages", "Diseñar las páginas principales"),
    ("Disconnected. Retrying in {} s.", "Sin conexión. Reintentando en {} s."),
    ("Display name", "Nombre visible"),
    ("Does not repeat", "No se repite"),
    ("Done", "Hecho"),
    ("Done this week", "Hechas esta semana"),
    ("Drop what is not working", "Dejar lo que no funciona"),
    ("Due date", "Fecha límite"),
    ("Due soon", "Vence pronto"),
    ("Due this week: {}", "Vencen esta semana: {}"),
    ("Edit milestone", "Editar hito"),
    ("Encrypting and uploading…", "Cifrando y subiendo…"),
    ("Encryption failed: {}", "El cifrado falló: {}"),
    ("Estimate", "Estimación"),
    ("Estimate (points)", "Estimación (puntos)"),
    ("Event", "Evento"),
    ("Every (in {})", "Cada (en {})"),
    ("Every day", "Cada día"),
    ("Every device here supports post-quantum encryption, but this project still uses the classical one.", "Todos los dispositivos admiten cifrado poscuántico, pero este proyecto sigue con el clásico."),
    ("Every month", "Cada mes"),
    ("Every open task has someone.", "Todas las tareas abiertas tienen responsable."),
    ("Every project", "Todos los proyectos"),
    ("Every week", "Cada semana"),
    ("Every weekday", "Cada día laborable"),
    ("Every year", "Cada año"),
    ("Everything", "Todo"),
    ("Everything assigned to you, in every project.", "Todo lo que tienes asignado, en todos los proyectos."),
    ("Feb", "feb"),
    ("File", "Archivo"),
    ("Filter", "Filtrar"),
    ("Filter tasks", "Filtrar tareas"),
    ("Filter tasks by title or label", "Filtrar tareas por título o etiqueta"),
    ("Final changes", "Cambios finales"),
    ("First delivery", "Primera entrega"),
    ("First month", "Primer mes"),
    ("First week", "Primera semana"),
    ("From the job post to the first day.", "De la oferta al primer día."),
    ("From the kickoff to the handover.", "Del arranque a la entrega final."),
    ("General", "General"),
    ("Go to", "Ir a"),
    ("Goals", "Objetivos"),
    ("Goals, work and review for three months.", "Objetivos, trabajo y revisión para tres meses."),
    ("Group by", "Agrupar por"),
    ("Guest", "Invitado"),
    ("Guests cannot create projects. Ask an admin of the workspace.", "Los invitados no pueden crear proyectos. Pídeselo a un administrador del espacio."),
    ("Guests see only the projects you add them to, and can comment there.", "Los invitados solo ven los proyectos a los que los añadas, y pueden comentar en ellos."),
    ("Guests who can see this project", "Invitados que pueden ver este proyecto"),
    ("Handover", "Entrega final"),
    ("Hello, {}", "Hola, {}"),
    ("Hello, {}.", "Hola, {}."),
    ("High", "Alta"),
    ("High contrast", "Alto contraste"),
    ("Hiring", "Contratación"),
    ("Hito posts each change to the address, signed with a secret. In Ágora, add an incoming Hito webhook to a channel and paste its address here.", "Hito envía cada cambio a la dirección, firmado con un secreto. En Ágora, añade a un canal un webhook entrante de Hito y pega aquí su dirección."),
    ("Hold the interviews", "Hacer las entrevistas"),
    ("Hold the one-month check-in", "Hacer el repaso del primer mes"),
    ("Home", "Inicio"),
    ("How Hito looks on this computer.", "Cómo se ve Hito en este equipo."),
    ("How many people may use it", "Cuántas personas pueden usarla"),
    ("How other services read and hear about your projects.", "Cómo otros servicios leen tus proyectos y reciben avisos."),
    ("Idea", "Idea"),
    ("Idea, production and the weeks it runs.", "Idea, producción y las semanas en que corre."),
    ("In progress", "En curso"),
    ("In review", "En revisión"),
    ("Insights", "Panorama"),
    ("Insights appear once the project has tasks.", "El panorama aparece cuando el proyecto tiene tareas."),
    ("Interface language", "Idioma de la interfaz"),
    ("Interface size", "Tamaño de la interfaz"),
    ("Interviews", "Entrevistas"),
    ("Introduce the team", "Presentar al equipo"),
    ("Invitation code", "Código de invitación"),
    ("Invitation code (if you have one)", "Código de invitación (si tienes uno)"),
    ("Invite people", "Invitar a gente"),
    ("Its projects, tasks and comments are deleted for everyone. This cannot be undone.", "Sus proyectos, tareas y comentarios se eliminan para todos. No se puede deshacer."),
    ("Its tasks stay in the project, without a milestone. This cannot be undone.", "Sus tareas se quedan en el proyecto, sin hito. No se puede deshacer."),
    ("Jan", "ene"),
    ("Join", "Unirse"),
    ("Join a workspace", "Unirse a un espacio de trabajo"),
    ("Jul", "jul"),
    ("Jun", "jun"),
    ("Keep", "Conservar"),
    ("Keep me signed in on this computer", "Mantener la sesión en este ordenador"),
    ("Keep these recovery codes somewhere safe. Each one signs you in once if you lose your authenticator app. They are shown only now.", "Guarda estos códigos de recuperación en un lugar seguro. Cada uno permite iniciar sesión una vez si pierdes tu app de autenticación. Solo se muestran ahora."),
    ("Keyboard shortcuts", "Atajos de teclado"),
    ("Kickoff", "Arranque"),
    ("Kickoff meeting", "Reunión de arranque"),
    ("Labels", "Etiquetas"),
    ("Language", "Idioma"),
    ("Language and time", "Idioma y hora"),
    ("Later", "Más adelante"),
    ("Launch", "Lanzamiento"),
    ("Leave or delete", "Salir o eliminar"),
    ("Leave workspace", "Salir del espacio de trabajo"),
    ("Less room between rows and controls.", "Menos espacio entre las filas y los controles."),
    ("Light", "Claro"),
    ("List", "Lista"),
    ("List the pages and what each is for", "Listar las páginas y para qué sirve cada una"),
    ("Live", "En marcha"),
    ("Loading…", "Cargando…"),
    ("Log out", "Cerrar sesión"),
    ("Low", "Baja"),
    ("Main menu", "Menú principal"),
    ("Make new codes", "Crear códigos nuevos"),
    ("Mar", "mar"),
    ("Mark as done", "Marcar como hecha"),
    ("Marketing campaign", "Campaña de marketing"),
    ("Maximize", "Maximizar"),
    ("May", "may"),
    ("Me", "Yo"),
    ("Member", "Miembro"),
    ("Members see every project and work on every task.", "Los miembros ven todos los proyectos y trabajan en todas las tareas."),
    ("Milestone", "Hito"),
    ("Milestone added", "Hito añadido"),
    ("Milestone changed", "Hito cambiado"),
    ("Milestone deleted", "Hito eliminado"),
    ("Milestone reached", "Hito alcanzado"),
    ("Milestones", "Hitos"),
    ("Milestones and tasks of every project, by date.", "Hitos y tareas de todos los proyectos, por fecha."),
    ("Milestones mark the points that matter: a delivery, a launch, a review.", "Los hitos marcan los momentos que importan: una entrega, un lanzamiento, una revisión."),
    ("Minimize", "Minimizar"),
    ("Months", "Meses"),
    ("My tasks", "Mis tareas"),
    ("Name", "Nombre"),
    ("Name saved.", "Nombre guardado."),
    ("New milestone", "Nuevo hito"),
    ("New password", "Contraseña nueva"),
    ("New project", "Nuevo proyecto"),
    ("New recovery codes…", "Nuevos códigos de recuperación…"),
    ("New task", "Nueva tarea"),
    ("Next: “{}” is on the board.", "Siguiente: «{}» ya está en el tablero."),
    ("Next: “{}”, due {}.", "Siguiente: «{}», para el {}."),
    ("No date", "Sin fecha"),
    ("No milestone", "Sin hito"),
    ("No milestone with a date is waiting.", "No hay ningún hito con fecha pendiente."),
    ("No projects yet.", "Aún no hay proyectos."),
    ("No projects yet. Create the first one with +.", "Aún no hay proyectos. Crea el primero con +."),
    ("No projects yet. Start one from a template above.", "Aún no hay proyectos. Empieza uno con una plantilla de arriba."),
    ("No projects you can see yet.", "Aún no hay proyectos que puedas ver."),
    ("No task matches these filters.", "Ninguna tarea cumple estos filtros."),
    ("No tasks here yet.", "Aún no hay tareas aquí."),
    ("Nobody", "Nadie"),
    ("Nodalia", "Nodalia"),
    ("Normal", "Normal"),
    ("Nothing assigned to you is open. Well done.", "No tienes nada asignado pendiente. Buen trabajo."),
    ("Nothing has a date yet.", "Todavía no hay nada con fecha."),
    ("Nothing has happened here yet.", "Aquí aún no ha pasado nada."),
    ("Nothing is due in the next two weeks.", "No vence nada en las próximas dos semanas."),
    ("Nothing is open.", "No hay nada abierto."),
    ("Nothing is overdue.", "No hay nada vencido."),
    ("Nothing matches.", "Nada coincide."),
    ("Nothing was finished in these weeks, so there is no pace to forecast from.", "No se terminó nada en estas semanas, así que no hay ritmo para hacer una previsión."),
    ("Notifications", "Notificaciones"),
    ("Notifications are not available on this desktop.", "Las notificaciones no están disponibles en este escritorio."),
    ("Notifications never include a task's title or its project.", "Las notificaciones nunca incluyen el título de la tarea ni su proyecto."),
    ("Nov", "nov"),
    ("Now", "Ahora"),
    ("Oct", "oct"),
    ("Offer", "Oferta"),
    ("On track", "Al día"),
    ("On. Signing in asks for a code from your authenticator app. Recovery codes left: {}.", "Activada. Al iniciar sesión se pide un código de tu app de autenticación. Códigos de recuperación restantes: {}."),
    ("Onboarding", "Incorporación"),
    ("Only owners and admins can rename the workspace.", "Solo los propietarios y administradores pueden renombrar el espacio de trabajo."),
    ("Only people with an invitation can register.", "Solo puede registrarse quien tenga invitación."),
    ("Only the workspace's owners and admins manage webhooks.", "Solo los propietarios y administradores del espacio gestionan los webhooks."),
    ("Open tasks", "Tareas abiertas"),
    ("Open tasks for you", "Tareas pendientes para ti"),
    ("Open tasks nobody has, in every project.", "Tareas abiertas sin responsable, en todos los proyectos."),
    ("Open tasks past their date, in every project.", "Tareas abiertas fuera de plazo, en todos los proyectos."),
    ("Open tasks, last 30 days", "Tareas abiertas, últimos 30 días"),
    ("Open the role", "Abrir la vacante"),
    ("Order the catering", "Encargar el catering"),
    ("Other devices", "Otros dispositivos"),
    ("Overdue", "Vencidas"),
    ("Overdue: {}", "Vencidas: {}"),
    ("Overview", "Resumen"),
    ("Owner", "Propietario"),
    ("Panels and lists change at once, with no animation.", "Los paneles y las listas cambian al instante, sin animación."),
    ("Part of Nodalia · Enterprise", "Parte de Nodalia · Empresa"),
    ("Password", "Contraseña"),
    ("Password changed. Other devices were signed out.", "Contraseña cambiada. Se cerró la sesión en los demás dispositivos."),
    ("Paste the invitation code someone in the workspace sent you.", "Pega el código de invitación que te envió alguien del espacio."),
    ("People", "Personas"),
    ("Pick a workspace first.", "Elige primero un espacio de trabajo."),
    ("Plan", "Planificar"),
    ("Plan, build, launch: three milestones.", "Planificar, construir, lanzar: tres hitos."),
    ("Points left", "Puntos pendientes"),
    ("Post-quantum: keys are agreed with ML-KEM-768 and X25519.", "Poscuántico: las claves se acuerdan con ML-KEM-768 y X25519."),
    ("Preferences", "Preferencias"),
    ("Preparation", "Preparación"),
    ("Prepare the accounts and the desk", "Preparar las cuentas y el puesto"),
    ("Prepare the announcement", "Preparar el anuncio"),
    ("Prepare the images", "Preparar las imágenes"),
    ("Priority", "Prioridad"),
    ("Privacy", "Privacidad"),
    ("Product launch", "Lanzamiento de producto"),
    ("Production", "Producción"),
    ("Profile and security", "Perfil y seguridad"),
    ("Progress", "Progreso"),
    ("Progress review", "Revisión de avance"),
    ("Project", "Proyecto"),
    ("Project archived", "Proyecto archivado"),
    ("Project changed", "Proyecto cambiado"),
    ("Project created", "Proyecto creado"),
    ("Project settings", "Ajustes del proyecto"),
    ("Project templates are written in the language chosen when the project is created.", "Las plantillas de proyecto se escriben en el idioma elegido al crear el proyecto."),
    ("Project view", "Vista de los proyectos"),
    ("Projects", "Proyectos"),
    ("Publish", "Publicar"),
    ("Quarter plan", "Plan trimestral"),
    ("Quit", "Salir"),
    ("Really leave", "Salir de verdad"),
    ("Really remove", "Quitar de verdad"),
    ("Recent projects", "Proyectos recientes"),
    ("Recovery code", "Código de recuperación"),
    ("Redirect the old addresses", "Redirigir las direcciones antiguas"),
    ("Reduce motion", "Reducir el movimiento"),
    ("Refresh", "Actualizar"),
    ("Registration is closed on this server.", "El registro está cerrado en este servidor."),
    ("Remove", "Quitar"),
    ("Removes your access for good. Your comments stay, under “Deleted account”.", "Pierdes el acceso para siempre. Tus comentarios se quedan, como «Cuenta eliminada»."),
    ("Rename", "Renombrar"),
    ("Repeat", "Repetir"),
    ("Repeat until", "Repetir hasta"),
    ("Report an issue", "Informar de un problema"),
    ("Report the results", "Informar de los resultados"),
    ("Restore", "Restaurar"),
    ("Retrospective", "Retrospectiva"),
    ("Review progress at the halfway point", "Revisar el avance a mitad de trimestre"),
    ("Review the old content", "Revisar el contenido antiguo"),
    ("Revoke", "Revocar"),
    ("Save", "Guardar"),
    ("Save file", "Guardar archivo"),
    ("Save name", "Guardar nombre"),
    ("Save the open task", "Guardar la tarea abierta"),
    ("Saved views", "Vistas guardadas"),
    ("Saved {}.", "Guardado {}."),
    ("Saving…", "Guardando…"),
    ("Scan this code with an authenticator app (any app that supports TOTP), or type the key. Then enter the six digits it shows.", "Escanea este código con una app de autenticación (cualquiera compatible con TOTP) o escribe la clave. Después introduce los seis dígitos que muestre."),
    ("Schedule the posts", "Programar las publicaciones"),
    ("Screen the applications", "Revisar las candidaturas"),
    ("See all", "Ver todo"),
    ("Send", "Enviar"),
    ("Send the invitations", "Enviar las invitaciones"),
    ("Send the invoice", "Enviar la factura"),
    ("Send the offer", "Enviar la oferta"),
    ("Send the welcome message", "Enviar el mensaje de bienvenida"),
    ("Send this code to the people you are inviting. It is shown only once.", "Envía este código a las personas que invitas. Solo se muestra una vez."),
    ("Sep", "sep"),
    ("Server", "Servidor"),
    ("Set the budget", "Fijar el presupuesto"),
    ("Set up the room", "Preparar la sala"),
    ("Settings", "Ajustes"),
    ("Share it with the team", "Compartirlo con el equipo"),
    ("Show older activity", "Mostrar actividad anterior"),
    ("Sign in", "Iniciar sesión"),
    ("Sign in to Hito", "Inicia sesión en Hito"),
    ("Sign out everywhere else. This device stays signed in.", "Cierra la sesión en todos los demás sitios. Este dispositivo sigue con la sesión abierta."),
    ("Sign out other devices", "Cerrar sesión en otros dispositivos"),
    ("Sign-in", "Inicio de sesión"),
    ("Signed in as @{}.", "Sesión iniciada como @{}."),
    ("Signed out of your other devices.", "Se cerró la sesión en tus otros dispositivos."),
    ("Signed out. Sign in again.", "Sesión cerrada. Vuelve a iniciar sesión."),
    ("Signing key (optional)", "Clave de firma (opcional)"),
    ("Someone", "Alguien"),
    ("Someone changed this task while you were editing it. It shows their version now.", "Alguien cambió esta tarea mientras la editabas. Ahora se muestra su versión."),
    ("Sort", "Ordenar"),
    ("Sprint planning", "Planificación del sprint"),
    ("Sprint review", "Revisión del sprint"),
    ("Start a project", "Empezar un proyecto"),
    ("Start date", "Fecha de inicio"),
    ("Start from", "Empezar desde"),
    ("Start on", "Empezar en"),
    ("Status", "Estado"),
    ("Stay", "Quedarme"),
    ("Stay signed in on this computer", "Mantener la sesión iniciada en este ordenador"),
    ("Structure", "Estructura"),
    ("Structure, design and launch of a site.", "Estructura, diseño y publicación de un sitio."),
    ("System", "Sistema"),
    ("Task", "Tarea"),
    ("Task added", "Tarea añadida"),
    ("Task assigned", "Tarea asignada"),
    ("Task changed", "Tarea cambiada"),
    ("Task completed", "Tarea completada"),
    ("Task deleted", "Tarea eliminada"),
    ("Task moved", "Tarea movida"),
    ("Task reopened", "Tarea reabierta"),
    ("Task titles, descriptions, checklists, labels, comments and milestone names are end-to-end encrypted: only your team's devices can read them. The server sees the rest: project names, who is assigned, statuses, priorities, dates and the activity log.", "Los títulos, descripciones, listas, etiquetas y comentarios de las tareas, y los nombres de los hitos, están cifrados de extremo a extremo: solo los dispositivos de tu equipo pueden leerlos. El servidor ve el resto: los nombres de los proyectos, a quién se asigna cada tarea, estados, prioridades, fechas y el registro de actividad."),
    ("Tasks", "Tareas"),
    ("Tasks done per week", "Tareas hechas por semana"),
    ("Tasks with a start or due date appear here as bars. Give them dates in the task panel.", "Las tareas con fecha de inicio o de entrega aparecen aquí como barras. Ponles fechas en el panel de la tarea."),
    ("Tasks, milestones and progress for your company, on a server you run yourself.", "Tareas, hitos y progreso para tu empresa, en un servidor que gestionas tú."),
    ("Team workload", "Carga del equipo"),
    ("Test it on a phone", "Probarlo en el móvil"),
    ("Test with five customers", "Probar con cinco clientes"),
    ("Thank the guests", "Agradecer a los invitados"),
    ("That already exists.", "Eso ya existe."),
    ("That code is not valid. Check the time on this computer and try again.", "Ese código no es válido. Comprueba la hora de este ordenador y vuelve a intentarlo."),
    ("That is not valid.", "Eso no es válido."),
    ("That no longer exists, or you cannot see it.", "Eso ya no existe, o no puedes verlo."),
    ("That project is no longer available.", "Ese proyecto ya no está disponible."),
    ("The address", "La dirección"),
    ("The attachments", "Los adjuntos"),
    ("The checklist item", "El elemento de la lista"),
    ("The comment", "El comentario"),
    ("The day", "El día"),
    ("The description", "La descripción"),
    ("The desktop's own", "Los del escritorio"),
    ("The display name", "El nombre visible"),
    ("The label", "La etiqueta"),
    ("The labels", "Las etiquetas"),
    ("The language of the interface, and how times and dates are written.", "El idioma de la interfaz y cómo se escriben las horas y las fechas."),
    ("The milestone name", "El nombre del hito"),
    ("The old recovery codes stop working. Enter a code from your authenticator app.", "Los códigos de recuperación anteriores dejan de funcionar. Introduce un código de tu app de autenticación."),
    ("The password", "La contraseña"),
    ("The password is not right.", "La contraseña no es correcta."),
    ("The project name", "El nombre del proyecto"),
    ("The project's description, milestones and tasks are end-to-end encrypted.", "La descripción, los hitos y las tareas del proyecto están cifrados de extremo a extremo."),
    ("The search", "La búsqueda"),
    ("The secret", "El secreto"),
    ("The server address is not valid.", "La dirección del servidor no es válida."),
    ("The server answered something unexpected. Is it running a compatible version of Hito?", "El servidor respondió algo inesperado. ¿Ejecuta una versión compatible de Hito?"),
    ("The server failed. Try again later.", "El servidor falló. Inténtalo más tarde."),
    ("The task, its checklist and its comments are deleted for everyone. This cannot be undone.", "La tarea, su lista y sus comentarios se eliminan para todos. No se puede deshacer."),
    ("The text", "El texto"),
    ("The title", "El título"),
    ("The token name", "El nombre del token"),
    ("The username", "El nombre de usuario"),
    ("The workspace name", "El nombre del espacio de trabajo"),
    ("The workspace's name and the people in it.", "El nombre del espacio de trabajo y sus personas."),
    ("Theme", "Tema"),
    ("They join as", "Se unen como"),
    ("This account uses two-step verification.", "Esta cuenta usa verificación en dos pasos."),
    ("This address uses http: passwords and everything the server sees travel unencrypted. Use it only on your own computer or network.", "Esta dirección usa http: las contraseñas y todo lo que ve el servidor viajan sin cifrar. Úsala solo en tu ordenador o tu red."),
    ("This cannot be undone. If you are the only owner of a workspace, hand it over or delete it first.", "No se puede deshacer. Si eres el único propietario de un espacio de trabajo, cédelo o elimínalo antes."),
    ("This computer", "Este equipo"),
    ("This device does not have this project's keys yet. They arrive when a teammate with access opens Hito.", "Este dispositivo aún no tiene las claves de este proyecto. Llegan cuando un compañero con acceso abre Hito."),
    ("This server does not accept new accounts.", "Este servidor no acepta cuentas nuevas."),
    ("This server stopped accepting post-quantum keys it accepted before.", "Este servidor dejó de aceptar claves poscuánticas que antes aceptaba."),
    ("This server stopped accepting post-quantum keys it accepted before. New projects will not be protected until it is fixed.", "Este servidor dejó de aceptar claves poscuánticas que antes aceptaba. Los proyectos nuevos no estarán protegidos hasta que se arregle."),
    ("This week", "Esta semana"),
    ("Time format", "Formato de hora"),
    ("Timeline", "Cronograma"),
    ("Title", "Título"),
    ("To do", "Por hacer"),
    ("Today", "Hoy"),
    ("Token name, e.g. Ágora", "Nombre del token, p. ej. Ágora"),
    ("Too many attempts. Wait a minute.", "Demasiados intentos. Espera un minuto."),
    ("Too many requests. Wait a moment and try again.", "Demasiadas peticiones. Espera un momento e inténtalo de nuevo."),
    ("Turn off", "Desactivar"),
    ("Turn off…", "Desactivar…"),
    ("Turn on", "Activar"),
    ("Turn on…", "Activar…"),
    ("Two-step verification", "Verificación en dos pasos"),
    ("Two-week sprint", "Sprint de dos semanas"),
    ("Type a command, a project or a task", "Escribe un comando, un proyecto o una tarea"),
    ("Type your username (@{}) to confirm", "Escribe tu nombre de usuario (@{}) para confirmar"),
    ("Type “{}” to confirm", "Escribe «{}» para confirmar"),
    ("Unassigned", "Sin asignar"),
    ("Unsaved changes", "Cambios sin guardar"),
    ("Upcoming milestones", "Próximos hitos"),
    ("Urgent", "Urgente"),
    ("Use a recovery code", "Usar un código de recuperación"),
    ("Use the authenticator app", "Usar la app de autenticación"),
    ("Username", "Usuario"),
    ("Valid for", "Válida durante"),
    ("Venue, guests and the day itself.", "El lugar, los invitados y el propio día."),
    ("Version {}", "Versión {}"),
    ("View", "Ver"),
    ("Waiting for this project's keys", "Esperando las claves de este proyecto"),
    ("Walk through the tools", "Recorrer las herramientas"),
    ("Webhooks", "Webhooks"),
    ("Website", "Sitio web"),
    ("Website redesign", "Rediseño web"),
    ("Website relaunch", "Renovación de la web"),
    ("Weeks", "Semanas"),
    ("What happened lately in every project.", "Lo que ha pasado últimamente en todos los proyectos."),
    ("What needs doing", "Qué hay que hacer"),
    ("What reaching it means (optional)", "Qué significa alcanzarlo (opcional)"),
    ("What this project is for (optional)", "Para qué es este proyecto (opcional)"),
    ("What you see when Hito opens.", "Lo que ves al abrir Hito."),
    ("When a task is assigned to me", "Cuando se me asigna una tarea"),
    ("When it is off, the session ends when the app closes.", "Si está desactivado, la sesión termina al cerrar la aplicación."),
    ("When this computer tells you about your work.", "Cuándo te avisa este equipo sobre tu trabajo."),
    ("Where tasks stand", "Cómo van las tareas"),
    ("Window", "Ventana"),
    ("Window buttons", "Botones de la ventana"),
    ("Without it, anyone with your password can sign in.", "Sin ella, cualquiera con tu contraseña puede iniciar sesión."),
    ("Workload", "Carga de trabajo"),
    ("Workspace", "Espacio de trabajo"),
    ("Workspace renamed.", "Espacio de trabajo renombrado."),
    ("Workspace settings", "Ajustes del espacio de trabajo"),
    ("Workspaces", "Espacios de trabajo"),
    ("Wrap-up", "Cierre"),
    ("Write a comment", "Escribe un comentario"),
    ("Write and publish the job post", "Redactar y publicar la oferta"),
    ("Write how often it repeats as a number from 1 to 99.", "Escribe cada cuánto se repite con un número del 1 al 99."),
    ("Write the brief", "Redactar el briefing"),
    ("Write the closing summary", "Escribir el resumen de cierre"),
    ("Write the copy", "Escribir los textos"),
    ("Write the date as YYYY-MM-DD.", "Escribe la fecha como AAAA-MM-DD."),
    ("Write the estimate as a whole number.", "Escribe la estimación como un número entero."),
    ("You are not allowed to do that.", "No tienes permiso para hacer eso."),
    ("You are the only owner. Make someone else an owner, or delete the workspace.", "Eres el único propietario. Nombra a otra persona propietaria o elimina el espacio de trabajo."),
    ("You lose access to its projects. Someone has to invite you again.", "Pierdes el acceso a sus proyectos. Alguien tendrá que invitarte de nuevo."),
    ("Your account", "Tu cuenta"),
    ("Your account was deleted.", "Tu cuenta se eliminó."),
    ("Your name, password, second factor and devices.", "Tu nombre, contraseña, segundo factor y dispositivos."),
    ("Your session ended. Sign in again.", "Tu sesión terminó. Inicia sesión de nuevo."),
    ("Your session on this computer.", "Tu sesión en este equipo."),
    ("a key package belongs to another device", "Un paquete de claves pertenece a otro dispositivo."),
    ("a key package is too large", "Un paquete de claves es demasiado grande."),
    ("a limit was reached; delete something first", "Se alcanzó un límite. Borra algo primero."),
    ("a new group starts at epoch 0", "Un grupo nuevo empieza en la época 0."),
    ("an API token cannot do this; sign in with the app", "Un token de API no puede hacer esto. Inicia sesión desde la app."),
    ("authentication failed", "La contraseña no es correcta."),
    ("days", "días"),
    ("design, backend", "diseño, backend"),
    ("enter the code from your authenticator app", "Escribe el código de tu app de autenticación."),
    ("guests can read and comment, not edit", "Los invitados pueden leer y comentar, pero no editar."),
    ("guests cannot create projects", "Los invitados no pueden crear proyectos."),
    ("it already exists", "Eso ya existe."),
    ("log in to continue", "Inicia sesión para continuar."),
    ("months", "meses"),
    ("must not be empty", "No puede estar vacío."),
    ("never used", "nunca usado"),
    ("not a valid key package", "No es un paquete de claves válido."),
    ("not an MLS GroupInfo", "No es un GroupInfo de MLS."),
    ("not an MLS message", "No es un mensaje de MLS."),
    ("not found", "No se encontró."),
    ("not valid base64", "No es base64 válido."),
    ("only owners and admins can change roles", "Solo los propietarios y administradores pueden cambiar los roles."),
    ("only owners and admins can rename the workspace", "Solo los propietarios y administradores pueden renombrar el espacio de trabajo."),
    ("only the workspace owner can delete it", "Solo el propietario puede eliminar el espacio de trabajo."),
    ("public_key is too long", "La clave pública es demasiado larga."),
    ("register this session's device first", "Registra antes el dispositivo de esta sesión."),
    ("server initialization is not authorized or already completed", "La inicialización del servidor no está autorizada o ya se completó."),
    ("someone else changed it first; reload it and try again", "Alguien lo cambió antes. Recárgalo e inténtalo de nuevo."),
    ("start again: the setup expired", "Empieza de nuevo: la configuración ha caducado."),
    ("storage failure", "Fallo de almacenamiento en el servidor."),
    ("that code is not valid", "Ese código no es válido."),
    ("that code is not valid; check the time on your device", "Ese código no es válido. Comprueba la hora de tu dispositivo."),
    ("that username is taken", "Ese nombre de usuario ya está en uso."),
    ("the assignee cannot see this project", "La persona asignada no puede ver este proyecto."),
    ("the milestone is not in this project", "El hito no pertenece a este proyecto."),
    ("the project's encryption moved on; catch up and try again", "El cifrado del proyecto avanzó. Ponte al día e inténtalo de nuevo."),
    ("the server failed; see its log", "El servidor falló. Mira su registro."),
    ("this invitation has expired or been used up", "Esta invitación caducó o ya se usó del todo."),
    ("this key belongs to another account", "Esta clave pertenece a otra cuenta."),
    ("this project already has a group; join it", "Este proyecto ya tiene un grupo. Únete a él."),
    ("too many devices", "Hay demasiados dispositivos."),
    ("too many key packages; publish fewer", "Hay demasiados paquetes de claves. Publica menos."),
    ("too many keys in one message", "Hay demasiadas claves en un mensaje."),
    ("too many requests; try again shortly", "Demasiadas peticiones. Espera un momento e inténtalo de nuevo."),
    ("two-step verification disabled", "Verificación en dos pasos desactivada."),
    ("two-step verification enabled", "Verificación en dos pasos activada."),
    ("two-step verification failed", "No se pudo completar la verificación en dos pasos."),
    ("two-step verification is already on", "La verificación en dos pasos ya está activada."),
    ("type the workspace's name exactly to confirm deleting it", "Escribe el nombre del espacio de trabajo exactamente para confirmar que lo eliminas."),
    ("type your username exactly to confirm deleting the account", "Escribe tu nombre de usuario exactamente para confirmar que eliminas la cuenta."),
    ("unexpected kind of MLS message", "Tipo de mensaje MLS inesperado."),
    ("used {}", "usado {}"),
    ("weeks", "semanas"),
    ("years", "años"),
    ("you are the only owner: make someone else an owner or delete the workspace", "Eres el único propietario: nombra a otra persona propietaria o elimina el espacio de trabajo."),
    ("you cannot change your own role: ask another owner, or delete the workspace", "No puedes cambiar tu propio rol: pídeselo a otro propietario o elimina el espacio de trabajo."),
    ("you cannot give or take that role: only owners manage admins and owners", "No puedes dar ni quitar ese rol: solo los propietarios gestionan administradores y propietarios."),
    ("you cannot remove this person", "No puedes quitar a esta persona."),
    ("you own a workspace: make someone else an owner, or delete the workspace, first", "Eres propietario de un espacio de trabajo: nombra antes a otra persona propietaria o elimínalo."),
    ("{} % done · {}", "{} % hecho · {}"),
    ("{} (you)", "{} (tú)"),
    ("{} added a milestone", "{} añadió un hito"),
    ("{} added a task", "{} añadió una tarea"),
    ("{} archived the project", "{} archivó el proyecto"),
    ("{} assigned a task", "{} asignó una tarea"),
    ("{} changed a milestone", "{} cambió un hito"),
    ("{} changed a task", "{} cambió una tarea"),
    ("{} changed the project", "{} cambió el proyecto"),
    ("{} commented on a task", "{} comentó una tarea"),
    ("{} completed a task", "{} completó una tarea"),
    ("{} contains characters that are not allowed", "{} contiene caracteres que no se permiten."),
    ("{} created the project", "{} creó el proyecto"),
    ("{} days ago", "hace {} días"),
    ("{} deleted a milestone", "{} eliminó un hito"),
    ("{} deleted a task", "{} eliminó una tarea"),
    ("{} is empty", "{} está vacío."),
    ("{} is too long (at most {} characters)", "{} es demasiado largo (máximo {} caracteres)."),
    ("{} is too short (at least {} characters)", "{} es demasiado corto (mínimo {} caracteres)."),
    ("{} moved a task", "{} movió una tarea"),
    ("{} of {} done", "{} de {} hechas"),
    ("{} of {} tasks done", "{} de {} tareas hechas"),
    ("{} pt", "{} pt"),
    ("{} reopened a task", "{} reabrió una tarea"),
    ("{} · up to {} people · until {}", "{} · hasta {} personas · hasta el {}"),
    ("Ágora #product", "Ágora #producto"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_locale_tags_are_recognised() {
        for tag in ["es", "es-ES", "es_ES.UTF-8", "es-419", "ES_mx", "es@euro"] {
            assert!(is_spanish(tag), "{tag}");
        }
        for tag in ["en-US", "en_GB.UTF-8", "et-EE", "", "C", "POSIX", "est"] {
            assert!(!is_spanish(tag), "{tag}");
        }
    }

    #[test]
    fn locale_tags_choose_the_language() {
        for (tag, lang) in [
            ("es_ES.UTF-8", Lang::Es),
            ("de-DE", Lang::De),
            ("de:en", Lang::De),
            ("pt_BR.UTF-8", Lang::PtBr),
            ("nn_NO", Lang::Nb),
            ("iw-IL", Lang::He),
            ("zh-CN", Lang::ZhHans),
            ("zh_TW.UTF-8", Lang::ZhHant),
            ("zh-Hans-HK", Lang::ZhHans),
            ("zh-Hant", Lang::ZhHant),
            ("et-EE", Lang::En),
            ("C", Lang::En),
            ("", Lang::En),
        ] {
            assert_eq!(from_tag(tag), lang, "{tag}");
        }
    }

    #[test]
    fn every_catalog_translates_the_same_strings_as_spanish() {
        for lang in Lang::ALL {
            if matches!(lang, Lang::En | Lang::Es) {
                continue;
            }
            let catalog = catalog(lang);
            assert_eq!(catalog.len(), SPANISH.len(), "{}", lang.code());
            assert_eq!(
                lang.catalog_text().lines().count(),
                SPANISH.len(),
                "{}",
                lang.code()
            );
            for (english, _) in SPANISH {
                let text = catalog.get(english).copied().unwrap_or_default();
                assert!(!text.is_empty(), "{}: {english}", lang.code());
                assert_eq!(
                    text.matches("{}").count(),
                    english.matches("{}").count(),
                    "{}: {english}",
                    lang.code()
                );
            }
        }
    }

    #[test]
    fn the_table_is_sorted_without_duplicates() {
        for pair in SPANISH.windows(2) {
            if let [(a, _), (b, _)] = pair {
                assert!(a < b, "{a:?} must come before {b:?} and appear once");
            }
        }
    }

    #[test]
    fn every_interface_string_has_spanish() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        let mut stack = vec![src];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if path.file_name().is_some_and(|n| n == "i18n.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                for marker in ["tr(", "trf("] {
                    for (at, _) in text.match_indices(marker) {
                        let before = text[..at].chars().next_back();
                        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                            continue;
                        }
                        let rest = text[at + marker.len()..].trim_start();
                        let Some(piece) = rest.strip_prefix('"') else {
                            continue;
                        };
                        let Some(end) = piece.find('"') else {
                            continue;
                        };
                        let english = &piece[..end];
                        if SPANISH
                            .binary_search_by(|(en, _)| en.cmp(&english))
                            .is_err()
                        {
                            missing.push(format!("{}: {english}", path.display()));
                        }
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "untranslated strings:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn a_failed_request_reads_in_spanish_without_english() {
        use hito_client::ClientError as E;
        use hito_protocol::{ApiError, ErrorCode};
        let api = |code, message: &str| E::Api {
            status: 400,
            error: ApiError {
                code,
                message: message.into(),
                field: None,
            },
        };
        set(Lang::Es);
        assert_eq!(
            explain(&api(ErrorCode::Conflict, "that username is taken")),
            "Ese nombre de usuario ya está en uso."
        );
        assert_eq!(
            explain(&api(ErrorCode::Invalid, "name is too long (80)")),
            "Eso no es válido."
        );
        assert_eq!(
            explain(&E::Network("timed out".into())),
            "No se puede llegar al servidor. Revisa la dirección y tu conexión."
        );
        set(Lang::En);
        assert_eq!(
            explain(&api(ErrorCode::Invalid, "name is too long (80)")),
            "name is too long (80)"
        );
        set(Lang::Es);
    }

    #[test]
    fn every_word_the_error_helpers_use_has_spanish() {
        let src = include_str!("i18n.rs");
        let from = src.find("pub fn explain_validation").unwrap_or(0);
        let to = src.find("const SPANISH").unwrap_or(src.len());
        let body = src.get(from..to).unwrap_or_default();
        let mut missing = Vec::new();
        for marker in ["tr(\"", "trf(\""] {
            for piece in body.split(marker).skip(1) {
                if let Some(end) = piece.find('"') {
                    let english = &piece[..end];
                    if !SPANISH.iter().any(|(en, _)| *en == english) {
                        missing.push(english.to_owned());
                    }
                }
            }
        }
        assert!(missing.is_empty(), "untranslated: {missing:?}");
    }

    #[test]
    fn a_client_side_check_reads_in_spanish() {
        use hito_core::validate::ValidationError as V;
        set(Lang::Es);
        assert_eq!(
            explain_validation(&V::Empty { field: "title" }),
            "El título está vacío."
        );
        assert_eq!(
            explain_validation(&V::TooLong {
                field: "project_name",
                max: 80
            }),
            "El nombre del proyecto es demasiado largo (máximo 80 caracteres)."
        );
    }

    #[test]
    fn placeholders_fill_in_order() {
        set(Lang::Es);
        assert_eq!(trf("{} of {} done", &["3", "5"]), "3 de 5 hechas");
        assert_eq!(tr("not in the table"), "not in the table");
        set(Lang::En);
        assert_eq!(trf("Hello, {}.", &["Ada"]), "Hello, Ada.");
        set(Lang::Es);
    }
}
