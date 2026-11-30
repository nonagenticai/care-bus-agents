//! The fixed customer-visible strings, in every supported language.
//!
//! These are the replies the assistant sends without a model: the FAQ fallback, the clarifying
//! questions, every [`compose_reply`](crate::interaction::compose_reply) outcome and the gate
//! handoff/block. Each language's [`Catalog`] is a translation of [`EN`], and `EN` is the
//! canonical text: its values are byte-identical to the strings this crate shipped before the
//! catalog existed. Placeholders (`{item}`, `{email}`, …) are replaced by [`fill`]; product
//! names, URLs, ids, `€` and the name George stay as they are in every language.

use crate::language;

/// One language's fixed assistant replies. Every field is a template; placeholders are filled by
/// [`fill`] and are identical across languages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Catalog {
    pub faq_fallback: &'static str,
    pub unclear_empty: &'static str,
    pub unclear_bootstrap: &'static str,
    /// `{names}`
    pub unclear_named: &'static str,
    /// `{items}`
    pub ask_order: &'static str,
    pub ask_reason: &'static str,
    pub ask_defect: &'static str,
    pub ask_error_type: &'static str,
    pub ask_question: &'static str,
    /// `{field}`
    pub ask_other: &'static str,
    /// `{reason}`
    pub failed: &'static str,
    pub not_eligible: &'static str,
    /// `{item}`, `{date}`
    pub delivered: &'static str,
    /// `{item}`, `{carrier}`, `{event}`, `{eta}`
    pub in_transit: &'static str,
    /// `{rma}`, `{item}`, `{carrier}`
    pub return_approved: &'static str,
    /// `{claim}`, `{item}`, `{next_step}`
    pub warranty_claim: &'static str,
    /// `{payment}`, `{refund}`, `{amount}`, `{eta}`
    pub payment_error: &'static str,
    /// `{edition}`, `{email}`
    pub ebook_sent: &'static str,
    /// `{edition}`, `{email}`
    pub ebook_waitlist: &'static str,
    pub ebook_failed: &'static str,
    /// `{product}`, `{email}`
    pub early_proposed: &'static str,
    /// `{summary}`
    pub early_summary_confirm: &'static str,
    /// `{product}`, `{email}`
    pub early_filed: &'static str,
    pub early_failed: &'static str,
    pub handover: &'static str,
    /// `{request}`
    pub generic_done: &'static str,
    pub checking: &'static str,
    pub turn_failed: &'static str,
    pub telegram_greeting: &'static str,
    pub telegram_new: &'static str,
    pub telegram_text_only: &'static str,
    pub handover_auto: &'static str,
    pub handover_close: &'static str,
    pub gate_handoff: &'static str,
    pub gate_block: &'static str,
}

/// English, the canonical text. These values are byte-identical to the strings the crate used
/// before the catalog existed.
pub const EN: Catalog = Catalog {
    faq_fallback: "I couldn't find an answer. A colleague will reply by email.",
    unclear_empty: "I can't take requests here yet. A colleague will reply by email.",
    unclear_bootstrap: "I can help with returns, warranty claims, deliveries, payments and general questions. What do you need?",
    unclear_named: "I can help with: {names}. What do you need?",
    ask_order: "Which order is this about? I can see {items}. For older orders, please share the order number.",
    ask_reason: "What's the reason you'd like to return it?",
    ask_defect: "What exactly is wrong with it?",
    ask_error_type: "Were you charged twice, or was a payment declined?",
    ask_question: "What's your question?",
    ask_other: "Could you tell me the {field}?",
    failed: "I couldn't finish this automatically ({reason}). A colleague will follow up by email today.",
    not_eligible: "This request isn't eligible.",
    delivered: "Your {item} was delivered on {date}.",
    in_transit: "Your {item} is with {carrier}. Last update: {event}. Expected: {eta}.",
    return_approved: "Return approved: {rma} for your {item}. A prepaid {carrier} label is on its way by email.",
    warranty_claim: "Warranty claim {claim} registered for your {item}. {next_step}",
    payment_error: "{payment} was a duplicate charge. Refund {refund} of €{amount} is issued and arrives within {eta}.",
    ebook_sent: "Done — the {edition} ebook is on its way to {email}.",
    ebook_waitlist: "The {edition} edition isn't published yet, so {email} is on its waitlist. George will send the link once it is published.",
    ebook_failed: "I couldn't file the ebook request. Please try again, or use https://nonagentic.ai/book/request.",
    early_proposed: "I can ask for early access to {product} for {email}. Reply yes to confirm.",
    early_summary_confirm: "{summary} Reply yes to confirm.",
    early_filed: "Filed — early access to {product} is registered for {email}. A confirmation is on its way.",
    early_failed: "I couldn't file the early-access request. Please try again in a moment.",
    handover: "I've brought George into this conversation — he may join shortly.",
    generic_done: "Your {request} request is done. A confirmation is on its way by email.",
    checking: "Thanks, I have everything I need. Checking this for you now.",
    turn_failed: "Sorry, I could not process your last message: the assistant is unavailable right now. Please send it again.",
    telegram_greeting: "Hello! I am the care-bus assistant. Send me a message and I will help. Send /new to start a fresh conversation.",
    telegram_new: "Started a new conversation. What can I help you with?",
    telegram_text_only: "Sorry, I can only read text messages.",
    handover_auto: "I'm handing this back to the assistant — you can keep talking here.",
    handover_close: "George has closed this conversation. Thank you for your message.",
    gate_handoff: "I'm handing this over to a colleague, who will get back to you shortly.",
    gate_block: "I can't continue with this request here. A colleague will follow up with you by email.",
};

/// Arabic.
pub const AR: Catalog = Catalog {
    faq_fallback: "لم أتمكن من العثور على إجابة. سيرد عليكم أحد الزملاء عبر البريد الإلكتروني.",
    unclear_empty: "لا يمكنني استقبال الطلبات هنا بعد. سيرد عليكم أحد الزملاء عبر البريد الإلكتروني.",
    unclear_bootstrap: "يمكنني مساعدتكم في المرتجعات ومطالبات الضمان وعمليات التسليم والمدفوعات والأسئلة العامة. ماذا تحتاجون؟",
    unclear_named: "يمكنني مساعدتكم في: {names}. ماذا تحتاجون؟",
    ask_order: "عن أي طلب يتعلق الأمر؟ أرى {items}. للطلبات الأقدم، يرجى مشاركة رقم الطلب.",
    ask_reason: "ما سبب رغبتكم في إعادته؟",
    ask_defect: "ما المشكلة فيه بالضبط؟",
    ask_error_type: "هل تم خصم المبلغ مرتين، أم تم رفض الدفع؟",
    ask_question: "ما سؤالكم؟",
    ask_other: "هل يمكنكم تزويدي بـ {field}؟",
    failed: "لم أتمكن من إتمام ذلك تلقائيًا ({reason}). سيتابع أحد الزملاء معكم عبر البريد الإلكتروني اليوم.",
    not_eligible: "هذا الطلب غير مؤهل.",
    delivered: "تم تسليم {item} الخاص بكم في {date}.",
    in_transit: "{item} الخاص بكم لدى {carrier}. آخر تحديث: {event}. الموعد المتوقع: {eta}.",
    return_approved: "تمت الموافقة على الإرجاع: {rma} لـ {item} الخاص بكم. ملصق {carrier} مدفوع مسبقًا في طريقه إليكم عبر البريد الإلكتروني.",
    warranty_claim: "تم تسجيل مطالبة الضمان {claim} لـ {item} الخاص بكم. {next_step}",
    payment_error: "{payment} كان خصمًا مكررًا. تم إصدار استرداد {refund} بقيمة €{amount} وسيصل خلال {eta}.",
    ebook_sent: "تم — النسخة الإلكترونية {edition} في طريقها إلى {email}.",
    ebook_waitlist: "لم تُنشر نسخة {edition} بعد، لذا تمت إضافة {email} إلى قائمة الانتظار. سيرسل George الرابط بمجرد نشرها.",
    ebook_failed: "لم أتمكن من تسجيل طلب الكتاب الإلكتروني. يرجى المحاولة مرة أخرى أو استخدام https://nonagentic.ai/book/request.",
    early_proposed: "يمكنني طلب وصول مبكر إلى {product} لـ {email}. ردّوا بـ«نعم» للتأكيد.",
    early_summary_confirm: "{summary} ردّوا بـ«نعم» للتأكيد.",
    early_filed: "تم التسجيل — الوصول المبكر إلى {product} مسجل لـ {email}. التأكيد في طريقه.",
    early_failed: "لم أتمكن من تسجيل طلب الوصول المبكر. يرجى المحاولة مرة أخرى بعد قليل.",
    handover: "أضفت George إلى هذه المحادثة — وقد ينضم قريبًا.",
    generic_done: "تم إنجاز طلبكم {request}. التأكيد في طريقه إليكم عبر البريد الإلكتروني.",
    checking: "شكرًا، لدي كل ما أحتاجه. أتحقق من ذلك الآن من أجلكم.",
    turn_failed: "عذرًا، لم أتمكن من معالجة رسالتك الأخيرة: المساعد غير متاح الآن. يرجى إرسالها مرة أخرى.",
    telegram_greeting: "مرحبًا! أنا مساعد care-bus. أرسلوا لي رسالة وسأساعدكم. أرسلوا /new لبدء محادثة جديدة.",
    telegram_new: "بدأت محادثة جديدة. كيف يمكنني مساعدتكم؟",
    telegram_text_only: "عذرًا، أستطيع قراءة الرسائل النصية فقط.",
    handover_auto: "أعيد هذه المحادثة إلى المساعد — يمكنكم متابعة الحديث هنا.",
    handover_close: "أغلق George هذه المحادثة. شكرًا على رسالتكم.",
    gate_handoff: "أحوّل هذه المحادثة إلى أحد الزملاء، وسيتواصل معكم قريبًا.",
    gate_block: "لا يمكنني متابعة هذا الطلب هنا. سيتابع أحد الزملاء معكم عبر البريد الإلكتروني.",
};

/// German.
pub const DE: Catalog = Catalog {
    faq_fallback: "Ich konnte keine Antwort finden. Ein Kollege wird Ihnen per E-Mail antworten.",
    unclear_empty: "Ich kann hier noch keine Anfragen annehmen. Ein Kollege wird Ihnen per E-Mail antworten.",
    unclear_bootstrap: "Ich kann bei Rücksendungen, Garantieansprüchen, Lieferungen, Zahlungen und allgemeinen Fragen helfen. Was brauchen Sie?",
    unclear_named: "Ich kann bei Folgendem helfen: {names}. Was brauchen Sie?",
    ask_order: "Um welche Bestellung handelt es sich? Ich sehe {items}. Bei älteren Bestellungen teilen Sie mir bitte die Bestellnummer mit.",
    ask_reason: "Aus welchem Grund möchten Sie die Ware zurückgeben?",
    ask_defect: "Was genau stimmt damit nicht?",
    ask_error_type: "Wurden Sie doppelt belastet, oder wurde eine Zahlung abgelehnt?",
    ask_question: "Was ist Ihre Frage?",
    ask_other: "Könnten Sie mir bitte den Wert für {field} nennen?",
    failed: "Ich konnte das nicht automatisch abschließen ({reason}). Ein Kollege wird sich heute per E-Mail bei Ihnen melden.",
    not_eligible: "Diese Anfrage erfüllt die Voraussetzungen nicht.",
    delivered: "Ihr Artikel {item} wurde am {date} geliefert.",
    in_transit: "Ihr Artikel {item} ist bei {carrier}. Letzte Aktualisierung: {event}. Voraussichtliche Zustellung: {eta}.",
    return_approved: "Rücksendung genehmigt: {rma} für Ihren Artikel {item}. Ein vorfrankiertes Versandetikett von {carrier} ist per E-Mail zu Ihnen unterwegs.",
    warranty_claim: "Garantieanspruch {claim} für Ihren Artikel {item} registriert. {next_step}",
    payment_error: "{payment} war eine doppelte Belastung. Die Erstattung {refund} über €{amount} wurde veranlasst und kommt innerhalb von {eta} an.",
    ebook_sent: "Erledigt — das E-Book „{edition}“ ist auf dem Weg zu {email}.",
    ebook_waitlist: "Die Ausgabe {edition} ist noch nicht veröffentlicht, daher steht {email} auf der Warteliste. George sendet den Link, sobald sie veröffentlicht ist.",
    ebook_failed: "Ich konnte die E-Book-Anfrage nicht einreichen. Bitte versuchen Sie es erneut oder nutzen Sie https://nonagentic.ai/book/request.",
    early_proposed: "Ich kann für {email} frühen Zugang zu {product} anfragen. Antworten Sie mit „Ja“, um zu bestätigen.",
    early_summary_confirm: "{summary} Antworten Sie mit „Ja“, um zu bestätigen.",
    early_filed: "Eingereicht — früher Zugang zu {product} ist für {email} registriert. Eine Bestätigung ist unterwegs.",
    early_failed: "Ich konnte die Anfrage für frühen Zugang nicht einreichen. Bitte versuchen Sie es gleich noch einmal.",
    handover: "Ich habe George in dieses Gespräch geholt — er könnte sich gleich dazuschalten.",
    generic_done: "Ihre Anfrage {request} ist abgeschlossen. Eine Bestätigung ist per E-Mail unterwegs.",
    checking: "Danke, ich habe alles, was ich brauche. Ich prüfe das jetzt für Sie.",
    turn_failed: "Entschuldigung, ich konnte Ihre letzte Nachricht nicht verarbeiten: Der Assistent ist derzeit nicht verfügbar. Bitte senden Sie sie erneut.",
    telegram_greeting: "Hallo! Ich bin der care-bus-Assistent. Senden Sie mir eine Nachricht, und ich helfe Ihnen. Senden Sie /new, um ein neues Gespräch zu beginnen.",
    telegram_new: "Neues Gespräch gestartet. Womit kann ich helfen?",
    telegram_text_only: "Entschuldigung, ich kann nur Textnachrichten lesen.",
    handover_auto: "Ich gebe das wieder an den Assistenten zurück — Sie können hier weiterreden.",
    handover_close: "George hat dieses Gespräch beendet. Vielen Dank für Ihre Nachricht.",
    gate_handoff: "Ich gebe das an einen Kollegen weiter, der sich in Kürze bei Ihnen meldet.",
    gate_block: "Ich kann diese Anfrage hier nicht fortführen. Ein Kollege wird sich per E-Mail bei Ihnen melden.",
};

/// Spanish.
pub const ES: Catalog = Catalog {
    faq_fallback: "No he encontrado una respuesta. Un compañero le responderá por correo electrónico.",
    unclear_empty: "Todavía no puedo recibir solicitudes aquí. Un compañero le responderá por correo electrónico.",
    unclear_bootstrap: "Puedo ayudarle con devoluciones, reclamaciones de garantía, entregas, pagos y preguntas generales. ¿Qué necesita?",
    unclear_named: "Puedo ayudarle con: {names}. ¿Qué necesita?",
    ask_order: "¿De qué pedido se trata? Veo {items}. Para pedidos más antiguos, comparta el número de pedido, por favor.",
    ask_reason: "¿Cuál es el motivo por el que desea devolverlo?",
    ask_defect: "¿Qué es exactamente lo que falla?",
    ask_error_type: "¿Le han cobrado dos veces o se ha rechazado un pago?",
    ask_question: "¿Cuál es su pregunta?",
    ask_other: "¿Podría indicarme cuál es {field}?",
    failed: "No he podido completarlo automáticamente ({reason}). Un compañero se pondrá en contacto con usted hoy por correo electrónico.",
    not_eligible: "Esta solicitud no es elegible.",
    delivered: "Su {item} se entregó el {date}.",
    in_transit: "Su {item} está con {carrier}. Última actualización: {event}. Entrega prevista: {eta}.",
    return_approved: "Devolución aprobada: {rma} para su {item}. Una etiqueta prepagada de {carrier} está de camino por correo electrónico.",
    warranty_claim: "Reclamación de garantía {claim} registrada para su {item}. {next_step}",
    payment_error: "{payment} fue un doble cargo. El reembolso {refund} de €{amount} se ha emitido y llegará en {eta}.",
    ebook_sent: "Hecho — el ebook {edition} está de camino a {email}.",
    ebook_waitlist: "La edición {edition} aún no se ha publicado, así que {email} está en su lista de espera. George enviará el enlace en cuanto se publique.",
    ebook_failed: "No he podido registrar la solicitud del ebook. Vuelva a intentarlo o utilice https://nonagentic.ai/book/request.",
    early_proposed: "Puedo solicitar acceso anticipado a {product} para {email}. Responda «sí» para confirmar.",
    early_summary_confirm: "{summary} Responda «sí» para confirmar.",
    early_filed: "Registrado — el acceso anticipado a {product} está confirmado para {email}. Una confirmación está en camino.",
    early_failed: "No he podido registrar la solicitud de acceso anticipado. Vuelva a intentarlo en un momento.",
    handover: "He incorporado a George a esta conversación; puede que se una en breve.",
    generic_done: "Su solicitud {request} está terminada. La confirmación está de camino por correo electrónico.",
    checking: "Gracias, ya tengo todo lo que necesito. Lo estoy comprobando ahora.",
    turn_failed: "Lo siento, no pude procesar tu último mensaje: el asistente no está disponible ahora. Vuelve a enviarlo.",
    telegram_greeting: "¡Hola! Soy el asistente de care-bus. Envíame un mensaje y te ayudaré. Envía /new para empezar una conversación nueva.",
    telegram_new: "Conversación nueva iniciada. ¿En qué puedo ayudarte?",
    telegram_text_only: "Lo siento, solo puedo leer mensajes de texto.",
    handover_auto: "Le devuelvo la conversación al asistente; puedes seguir hablando aquí.",
    handover_close: "George ha cerrado esta conversación. Gracias por tu mensaje.",
    gate_handoff: "Voy a pasar esto a un compañero, que se pondrá en contacto con usted en breve.",
    gate_block: "No puedo continuar con esta solicitud aquí. Un compañero se pondrá en contacto con usted por correo electrónico.",
};

/// French.
pub const FR: Catalog = Catalog {
    faq_fallback: "Je n'ai pas trouvé de réponse. Un collègue vous répondra par e-mail.",
    unclear_empty: "Je ne peux pas encore prendre de demandes ici. Un collègue vous répondra par e-mail.",
    unclear_bootstrap: "Je peux vous aider pour les retours, les réclamations de garantie, les livraisons, les paiements et les questions générales. De quoi avez-vous besoin ?",
    unclear_named: "Je peux vous aider pour : {names}. De quoi avez-vous besoin ?",
    ask_order: "De quelle commande s'agit-il ? Je vois {items}. Pour les commandes plus anciennes, merci de me communiquer le numéro de commande.",
    ask_reason: "Pour quelle raison souhaitez-vous le retourner ?",
    ask_defect: "Qu'est-ce qui ne va pas exactement ?",
    ask_error_type: "Avez-vous été débité deux fois, ou un paiement a-t-il été refusé ?",
    ask_question: "Quelle est votre question ?",
    ask_other: "Pourriez-vous me préciser {field} ?",
    failed: "Je n'ai pas pu terminer cette opération automatiquement ({reason}). Un collègue vous recontactera aujourd'hui par e-mail.",
    not_eligible: "Cette demande n'est pas éligible.",
    delivered: "La livraison de votre {item} a eu lieu le {date}.",
    in_transit: "Votre {item} est chez {carrier}. Dernière mise à jour : {event}. Livraison prévue : {eta}.",
    return_approved: "Retour approuvé : {rma} pour votre {item}. Une étiquette prépayée {carrier} vous arrive par e-mail.",
    warranty_claim: "Réclamation de garantie {claim} enregistrée pour votre {item}. {next_step}",
    payment_error: "{payment} était un double débit. Le remboursement {refund} de €{amount} a été émis et arrivera sous {eta}.",
    ebook_sent: "Terminé — l'ebook {edition} est en route vers {email}.",
    ebook_waitlist: "L'édition {edition} n'est pas encore publiée, donc {email} est sur sa liste d'attente. George enverra le lien dès sa publication.",
    ebook_failed: "Je n'ai pas pu enregistrer la demande d'ebook. Veuillez réessayer ou utiliser https://nonagentic.ai/book/request.",
    early_proposed: "Je peux demander un accès anticipé à {product} pour {email}. Répondez oui pour confirmer.",
    early_summary_confirm: "{summary} Répondez oui pour confirmer.",
    early_filed: "Enregistré — l'accès anticipé à {product} est bien noté pour {email}. Une confirmation est en route.",
    early_failed: "Je n'ai pas pu enregistrer la demande d'accès anticipé. Veuillez réessayer dans un instant.",
    handover: "J'ai fait entrer George dans cette conversation — il pourrait vous rejoindre sous peu.",
    generic_done: "Votre demande {request} est terminée. Une confirmation vous arrive par e-mail.",
    checking: "Merci, j'ai tout ce qu'il me faut. Je vérifie cela pour vous dès maintenant.",
    turn_failed: "Désolé, je n'ai pas pu traiter votre dernier message : l'assistant est indisponible pour le moment. Veuillez le renvoyer.",
    telegram_greeting: "Bonjour ! Je suis l'assistant care-bus. Envoyez-moi un message et je vous aiderai. Envoyez /new pour démarrer une nouvelle conversation.",
    telegram_new: "Nouvelle conversation démarrée. Comment puis-je vous aider ?",
    telegram_text_only: "Désolé, je ne peux lire que les messages texte.",
    handover_auto: "Je repasse la conversation à l'assistant — vous pouvez continuer à écrire ici.",
    handover_close: "George a clôturé cette conversation. Merci pour votre message.",
    gate_handoff: "Je transmets cette conversation à un collègue, qui vous répondra sous peu.",
    gate_block: "Je ne peux pas poursuivre cette demande ici. Un collègue vous répondra par e-mail.",
};

/// Hebrew.
pub const HE: Catalog = Catalog {
    faq_fallback: "לא הצלחתי למצוא תשובה. עמית מהצוות יחזור אליכם בדואר אלקטרוני.",
    unclear_empty: "עדיין איני יכול לקבל בקשות כאן. עמית מהצוות יחזור אליכם בדואר אלקטרוני.",
    unclear_bootstrap: "אני יכול לעזור בהחזרות, בתביעות אחריות, במשלוחים, בתשלומים ובשאלות כלליות. מה אתם צריכים?",
    unclear_named: "אני יכול לעזור בתחומים הבאים: {names}. מה אתם צריכים?",
    ask_order: "על איזו הזמנה מדובר? אני רואה {items}. להזמנות ישנות יותר, אנא שתפו את מספר ההזמנה.",
    ask_reason: "מה הסיבה שבגללה תרצו להחזיר אותו?",
    ask_defect: "מה בדיוק לא תקין בו?",
    ask_error_type: "חויבתם פעמיים, או שתשלום נדחה?",
    ask_question: "מה השאלה שלכם?",
    ask_other: "תוכלו למסור לי {field}?",
    failed: "לא הצלחתי להשלים זאת אוטומטית ({reason}). עמית מהצוות יחזור אליכם בדואר אלקטרוני היום.",
    not_eligible: "הבקשה הזו אינה עומדת בתנאים.",
    delivered: "{item} שלכם נמסר ב-{date}.",
    in_transit: "{item} שלכם אצל {carrier}. עדכון אחרון: {event}. צפי לאספקה: {eta}.",
    return_approved: "ההחזרה אושרה: {rma} עבור {item} שלכם. תווית {carrier} בתשלום מראש בדרך אליכם בדואר אלקטרוני.",
    warranty_claim: "תביעת אחריות {claim} נרשמה עבור {item} שלכם. {next_step}",
    payment_error: "{payment} היה חיוב כפול. החזר {refund} בסך €{amount} הונפק ויגיע בתוך {eta}.",
    ebook_sent: "בוצע — המהדורה האלקטרונית {edition} בדרך אל {email}.",
    ebook_waitlist: "המהדורה {edition} טרם פורסמה, לכן {email} נמצא ברשימת ההמתנה. George ישלח את הקישור ברגע שתתפרסם.",
    ebook_failed: "לא הצלחתי לרשום את בקשת הספר האלקטרוני. אנא נסו שוב או השתמשו בכתובת https://nonagentic.ai/book/request.",
    early_proposed: "אני יכול לבקש גישה מוקדמת ל-{product} עבור {email}. השיבו 'כן' כדי לאשר.",
    early_summary_confirm: "{summary} השיבו 'כן' כדי לאשר.",
    early_filed: "נרשם — גישה מוקדמת ל-{product} רשומה עבור {email}. אישור בדרך.",
    early_failed: "לא הצלחתי לרשום את בקשת הגישה המוקדמת. אנא נסו שוב בעוד רגע.",
    handover: "הוספתי את George לשיחה הזו — ייתכן שיצטרף בקרוב.",
    generic_done: "בקשת {request} שלכם הושלמה. אישור בדרך אליכם בדואר אלקטרוני.",
    checking: "תודה, יש לי כל מה שאני צריך. אני בודק זאת כעת עבורך.",
    turn_failed: "מצטער, לא הצלחתי לעבד את הודעתך האחרונה: העוזר אינו זמין כעת. אנא שלח/י אותה שוב.",
    telegram_greeting: "שלום! אני העוזר של care-bus. שלח/י לי הודעה ואעזור. שלח/י /new כדי להתחיל שיחה חדשה.",
    telegram_new: "התחלתי שיחה חדשה. במה אני יכול לעזור?",
    telegram_text_only: "מצטער, אני יכול לקרוא רק הודעות טקסט.",
    handover_auto: "אני מחזיר את השיחה לעוזר — אפשר להמשיך לדבר כאן.",
    handover_close: "George סגר את השיחה הזו. תודה על הודעתך.",
    gate_handoff: "אני מעביר את זה לעמית מהצוות, שיחזור אליכם בקרוב.",
    gate_block: "איני יכול להמשיך עם הבקשה הזו כאן. עמית מהצוות יחזור אליכם בדואר אלקטרוני.",
};

/// Dutch.
pub const NL: Catalog = Catalog {
    faq_fallback: "Ik kon geen antwoord vinden. Een collega reageert per e-mail.",
    unclear_empty: "Ik kan hier nog geen verzoeken aannemen. Een collega reageert per e-mail.",
    unclear_bootstrap: "Ik kan u helpen met retouren, garantieclaims, leveringen, betalingen en algemene vragen. Wat heeft u nodig?",
    unclear_named: "Ik kan u helpen met: {names}. Wat heeft u nodig?",
    ask_order: "Om welke bestelling gaat het? Ik zie {items}. Voor oudere bestellingen kunt u het bestelnummer doorgeven.",
    ask_reason: "Wat is de reden dat u het wilt retourneren?",
    ask_defect: "Wat is er precies mis mee?",
    ask_error_type: "Is er twee keer afgeschreven, of is een betaling geweigerd?",
    ask_question: "Wat is uw vraag?",
    ask_other: "Kunt u mij laten weten wat {field} is?",
    failed: "Ik kon dit niet automatisch afronden ({reason}). Een collega neemt vandaag per e-mail contact met u op.",
    not_eligible: "Dit verzoek komt niet in aanmerking.",
    delivered: "Uw {item} is op {date} geleverd.",
    in_transit: "Uw {item} is bij {carrier}. Laatste update: {event}. Verwachte levering: {eta}.",
    return_approved: "Retour goedgekeurd: {rma} voor uw {item}. Een voorbetaald verzendlabel van {carrier} komt per e-mail naar u toe.",
    warranty_claim: "Garantieclaim {claim} geregistreerd voor uw {item}. {next_step}",
    payment_error: "{payment} was een dubbele afschrijving. De terugbetaling {refund} van €{amount} is in gang gezet en komt binnen {eta} aan.",
    ebook_sent: "Klaar — de editie {edition} van het ebook is onderweg naar {email}.",
    ebook_waitlist: "De editie {edition} is nog niet gepubliceerd, dus {email} staat op de wachtlijst. George stuurt de link zodra deze verschijnt.",
    ebook_failed: "Ik kon het ebook-verzoek niet indienen. Probeer het opnieuw of gebruik https://nonagentic.ai/book/request.",
    early_proposed: "Ik kan voor {email} vroegtijdige toegang tot {product} aanvragen. Antwoord met ja om te bevestigen.",
    early_summary_confirm: "{summary} Antwoord met ja om te bevestigen.",
    early_filed: "Ingediend — vroegtijdige toegang tot {product} is geregistreerd voor {email}. Een bevestiging is onderweg.",
    early_failed: "Ik kon de aanvraag voor vroegtijdige toegang niet indienen. Probeer het zo meteen opnieuw.",
    handover: "Ik heb George aan dit gesprek toegevoegd — hij sluit mogelijk zo aan.",
    generic_done: "Uw verzoek {request} is afgerond. Een bevestiging is per e-mail onderweg.",
    checking: "Bedankt, ik heb alles wat ik nodig heb. Ik controleer dit nu voor u.",
    turn_failed: "Sorry, ik kon je laatste bericht niet verwerken: de assistent is nu niet beschikbaar. Stuur het opnieuw.",
    telegram_greeting: "Hallo! Ik ben de care-bus-assistent. Stuur me een bericht en ik help je. Stuur /new om een nieuw gesprek te beginnen.",
    telegram_new: "Nieuw gesprek gestart. Waarmee kan ik helpen?",
    telegram_text_only: "Sorry, ik kan alleen tekstberichten lezen.",
    handover_auto: "Ik geef dit terug aan de assistent — je kunt hier verder praten.",
    handover_close: "George heeft dit gesprek gesloten. Bedankt voor je bericht.",
    gate_handoff: "Ik draag dit over aan een collega, die binnenkort contact met u opneemt.",
    gate_block: "Ik kan dit verzoek hier niet voortzetten. Een collega neemt per e-mail contact met u op.",
};

/// Polish.
pub const PL: Catalog = Catalog {
    faq_fallback: "Nie udało mi się znaleźć odpowiedzi. Współpracownik odpowie e-mailem.",
    unclear_empty: "Nie mogę tu jeszcze przyjmować zgłoszeń. Współpracownik odpowie e-mailem.",
    unclear_bootstrap: "Pomogę w sprawie zwrotów, reklamacji gwarancyjnych, dostaw, płatności i ogólnych pytań. Czego potrzebujesz?",
    unclear_named: "Pomogę w sprawie: {names}. Czego potrzebujesz?",
    ask_order: "Którego zamówienia dotyczy sprawa? Widzę {items}. W przypadku starszych zamówień podaj numer zamówienia.",
    ask_reason: "Jaki jest powód zwrotu?",
    ask_defect: "Co dokładnie jest z nim nie tak?",
    ask_error_type: "Obciążono Cię dwa razy, czy płatność została odrzucona?",
    ask_question: "Jakie masz pytanie?",
    ask_other: "Czy możesz podać {field}?",
    failed: "Nie udało mi się tego automatycznie dokończyć ({reason}). Współpracownik skontaktuje się z Tobą e-mailem jeszcze dziś.",
    not_eligible: "To zgłoszenie nie kwalifikuje się do rozpatrzenia.",
    delivered: "Twój produkt {item} został dostarczony w dniu {date}.",
    in_transit: "Twój produkt {item} znajduje się u przewoźnika {carrier}. Ostatnia aktualizacja: {event}. Przewidywana dostawa: {eta}.",
    return_approved: "Zwrot zatwierdzony: {rma} dla Twojego produktu {item}. Przedpłacona etykieta {carrier} trafi do Ciebie e-mailem.",
    warranty_claim: "Reklamacja gwarancyjna {claim} zarejestrowana dla Twojego produktu {item}. {next_step}",
    payment_error: "{payment} to podwójne obciążenie. Zwrot {refund} w kwocie €{amount} został zlecony i dotrze w ciągu {eta}.",
    ebook_sent: "Gotowe — ebook w wersji {edition} jest w drodze na adres {email}.",
    ebook_waitlist: "Wydanie {edition} nie zostało jeszcze opublikowane, więc {email} znajduje się na liście oczekujących. George wyśle link, gdy tylko się ukaże.",
    ebook_failed: "Nie udało mi się zgłosić prośby o ebooka. Spróbuj ponownie lub użyj https://nonagentic.ai/book/request.",
    early_proposed: "Mogę poprosić o wcześniejszy dostęp do {product} dla {email}. Odpowiedz „tak”, aby potwierdzić.",
    early_summary_confirm: "{summary} Odpowiedz „tak”, aby potwierdzić.",
    early_filed: "Zgłoszone — wcześniejszy dostęp do {product} jest zarejestrowany dla {email}. Potwierdzenie jest w drodze.",
    early_failed: "Nie udało mi się zgłosić prośby o wcześniejszy dostęp. Spróbuj ponownie za chwilę.",
    handover: "Włączyłem George'a do tej rozmowy — może dołączyć wkrótce.",
    generic_done: "Twoje zgłoszenie {request} zostało zrealizowane. Potwierdzenie jest w drodze e-mailem.",
    checking: "Dziękuję, mam wszystko, czego potrzebuję. Sprawdzam to teraz dla Ciebie.",
    turn_failed: "Przepraszam, nie mogłem przetworzyć Twojej ostatniej wiadomości: asystent jest teraz niedostępny. Wyślij ją ponownie.",
    telegram_greeting: "Cześć! Jestem asystentem care-bus. Wyślij mi wiadomość, a pomogę. Wyślij /new, aby rozpocząć nową rozmowę.",
    telegram_new: "Rozpoczęto nową rozmowę. W czym mogę pomóc?",
    telegram_text_only: "Przepraszam, odczytuję tylko wiadomości tekstowe.",
    handover_auto: "Przekazuję to z powrotem asystentowi — możesz tu dalej rozmawiać.",
    handover_close: "George zakończył tę rozmowę. Dziękujemy za wiadomość.",
    gate_handoff: "Przekazuję tę sprawę współpracownikowi, który wkrótce się z Tobą skontaktuje.",
    gate_block: "Nie mogę tutaj kontynuować tego zgłoszenia. Współpracownik skontaktuje się z Tobą e-mailem.",
};

/// The catalog for a language value, normalised leniently (`de-DE` is German); an unknown or
/// empty value is English.
pub fn catalog(language: &str) -> &'static Catalog {
    match language::normalise(Some(language)) {
        "ar" => &AR,
        "de" => &DE,
        "es" => &ES,
        "fr" => &FR,
        "he" => &HE,
        "nl" => &NL,
        "pl" => &PL,
        _ => &EN,
    }
}

/// Replace each `{name}` whose `name` appears in `vars` with its value. A placeholder without a
/// variable stays as written, and a value is copied verbatim: braces inside it are not expanded
/// again.
pub fn fill(template: &str, vars: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let name = &after[..close];
        match vars.iter().find(|(key, _)| *key == name) {
            Some((_, value)) => out.push_str(value),
            None => {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every field of a catalog, by name. The destructuring is exhaustive on purpose: adding a
    /// field to [`Catalog`] stops this file compiling until the test knows it.
    fn templates(c: &Catalog) -> [(&'static str, &'static str); 35] {
        let Catalog {
            faq_fallback,
            unclear_empty,
            unclear_bootstrap,
            unclear_named,
            ask_order,
            ask_reason,
            ask_defect,
            ask_error_type,
            ask_question,
            ask_other,
            failed,
            not_eligible,
            delivered,
            in_transit,
            return_approved,
            warranty_claim,
            payment_error,
            ebook_sent,
            ebook_waitlist,
            ebook_failed,
            early_proposed,
            early_summary_confirm,
            early_filed,
            early_failed,
            handover,
            generic_done,
            checking,
            turn_failed,
            telegram_greeting,
            telegram_new,
            telegram_text_only,
            handover_auto,
            handover_close,
            gate_handoff,
            gate_block,
        } = *c;
        [
            ("faq_fallback", faq_fallback),
            ("unclear_empty", unclear_empty),
            ("unclear_bootstrap", unclear_bootstrap),
            ("unclear_named", unclear_named),
            ("ask_order", ask_order),
            ("ask_reason", ask_reason),
            ("ask_defect", ask_defect),
            ("ask_error_type", ask_error_type),
            ("ask_question", ask_question),
            ("ask_other", ask_other),
            ("failed", failed),
            ("not_eligible", not_eligible),
            ("delivered", delivered),
            ("in_transit", in_transit),
            ("return_approved", return_approved),
            ("warranty_claim", warranty_claim),
            ("payment_error", payment_error),
            ("ebook_sent", ebook_sent),
            ("ebook_waitlist", ebook_waitlist),
            ("ebook_failed", ebook_failed),
            ("early_proposed", early_proposed),
            ("early_summary_confirm", early_summary_confirm),
            ("early_filed", early_filed),
            ("early_failed", early_failed),
            ("handover", handover),
            ("generic_done", generic_done),
            ("gate_handoff", gate_handoff),
            ("gate_block", gate_block),
            ("checking", checking),
            ("turn_failed", turn_failed),
            ("telegram_greeting", telegram_greeting),
            ("telegram_new", telegram_new),
            ("telegram_text_only", telegram_text_only),
            ("handover_auto", handover_auto),
            ("handover_close", handover_close),
        ]
    }

    /// Every `{placeholder}` in a template, sorted, so two templates can be compared as multisets.
    fn placeholders(template: &str) -> Vec<&str> {
        let mut names = Vec::new();
        let mut rest = template;
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            let Some(close) = after.find('}') else {
                break;
            };
            names.push(&after[..close]);
            rest = &after[close + 1..];
        }
        names.sort_unstable();
        names
    }

    #[test]
    fn every_language_has_every_template() {
        let catalogs: [(&str, &'static Catalog); 8] = [
            ("ar", &AR),
            ("de", &DE),
            ("en", &EN),
            ("es", &ES),
            ("fr", &FR),
            ("he", &HE),
            ("nl", &NL),
            ("pl", &PL),
        ];
        for (code, catalog_for_code) in catalogs {
            // Values, not addresses: a `const` is inlined per use, so pointer identity proves codegen, not
            // behaviour. `Catalog` is `PartialEq`, so the whole value is compared.
            assert_eq!(
                catalog(code),
                catalog_for_code,
                "catalog({code}) must return the {code} catalog"
            );
            assert_eq!(
                catalog(&code.to_uppercase()),
                catalog_for_code,
                "catalog({code}) must accept the code in any case"
            );
        }
        assert_eq!(catalog("de-DE"), &DE);
        assert_eq!(catalog("pt_BR"), &EN);
        assert_eq!(catalog(""), &EN);

        let english = templates(&EN);
        for (code, catalog_for_code) in catalogs {
            let translated = templates(catalog_for_code);
            for (index, ((en_name, en_text), (name, text))) in
                english.iter().zip(translated.iter()).enumerate()
            {
                assert_eq!(name, en_name, "{code}: field {index} differs");
                assert_eq!(
                    placeholders(text),
                    placeholders(en_text),
                    "{code}: {en_name} must keep EN's placeholders"
                );
            }
        }
    }

    #[test]
    fn fill_replaces_only_named_placeholders() {
        assert_eq!(
            fill(
                "Your {item} was delivered on {date}.",
                &[("item", "Kiln"), ("date", "2026-11-29")]
            ),
            "Your Kiln was delivered on 2026-11-29."
        );
        assert_eq!(
            fill("Hello {name}, {other}.", &[("name", "George")]),
            "Hello George, {other}."
        );
        assert_eq!(fill("{a}{b}", &[("a", "1")]), "1{b}");
        assert_eq!(fill("No placeholders.", &[("x", "y")]), "No placeholders.");
        assert_eq!(fill("{unclosed", &[]), "{unclosed");
        // A value is copied verbatim: its braces are never scanned again.
        assert_eq!(fill("{a}", &[("a", "{b}"), ("b", "x")]), "{b}");
    }

    #[test]
    fn english_templates_are_byte_exact() {
        assert_eq!(
            EN.faq_fallback,
            "I couldn't find an answer. A colleague will reply by email."
        );
        assert_eq!(
            EN.ask_order,
            "Which order is this about? I can see {items}. For older orders, please share the order number."
        );
        assert_eq!(
            EN.payment_error,
            "{payment} was a duplicate charge. Refund {refund} of €{amount} is issued and arrives within {eta}."
        );
        assert_eq!(
            EN.ebook_waitlist,
            "The {edition} edition isn't published yet, so {email} is on its waitlist. George will send the link once it is published."
        );
        assert_eq!(
            EN.handover,
            "I've brought George into this conversation — he may join shortly."
        );
        assert_eq!(
            EN.gate_block,
            "I can't continue with this request here. A colleague will follow up with you by email."
        );
        assert_eq!(
            EN.checking,
            "Thanks, I have everything I need. Checking this for you now."
        );
        assert_eq!(
            EN.turn_failed,
            "Sorry, I could not process your last message: the assistant is unavailable right now. Please send it again."
        );
        assert_eq!(
            EN.telegram_greeting,
            "Hello! I am the care-bus assistant. Send me a message and I will help. Send /new to start a fresh conversation."
        );
        assert_eq!(
            EN.telegram_new,
            "Started a new conversation. What can I help you with?"
        );
        assert_eq!(
            EN.telegram_text_only,
            "Sorry, I can only read text messages."
        );
        assert_eq!(
            EN.handover_auto,
            "I'm handing this back to the assistant — you can keep talking here."
        );
        assert_eq!(
            EN.handover_close,
            "George has closed this conversation. Thank you for your message."
        );
        // The rest of the 35 fields are pinned too, so no template can drift from the text it replaced.
        assert_eq!(
            EN.unclear_empty,
            "I can't take requests here yet. A colleague will reply by email."
        );
        assert_eq!(
            EN.unclear_bootstrap,
            "I can help with returns, warranty claims, deliveries, payments and general questions. What do you need?"
        );
        assert_eq!(
            EN.unclear_named,
            "I can help with: {names}. What do you need?"
        );
        assert_eq!(EN.ask_reason, "What's the reason you'd like to return it?");
        assert_eq!(EN.ask_defect, "What exactly is wrong with it?");
        assert_eq!(
            EN.ask_error_type,
            "Were you charged twice, or was a payment declined?"
        );
        assert_eq!(EN.ask_question, "What's your question?");
        assert_eq!(EN.ask_other, "Could you tell me the {field}?");
        assert_eq!(
            EN.failed,
            "I couldn't finish this automatically ({reason}). A colleague will follow up by email today."
        );
        assert_eq!(EN.not_eligible, "This request isn't eligible.");
        assert_eq!(EN.delivered, "Your {item} was delivered on {date}.");
        assert_eq!(
            EN.in_transit,
            "Your {item} is with {carrier}. Last update: {event}. Expected: {eta}."
        );
        assert_eq!(
            EN.return_approved,
            "Return approved: {rma} for your {item}. A prepaid {carrier} label is on its way by email."
        );
        assert_eq!(
            EN.warranty_claim,
            "Warranty claim {claim} registered for your {item}. {next_step}"
        );
        assert_eq!(
            EN.ebook_sent,
            "Done — the {edition} ebook is on its way to {email}."
        );
        assert_eq!(
            EN.ebook_failed,
            "I couldn't file the ebook request. Please try again, or use https://nonagentic.ai/book/request."
        );
        assert_eq!(
            EN.early_proposed,
            "I can ask for early access to {product} for {email}. Reply yes to confirm."
        );
        assert_eq!(EN.early_summary_confirm, "{summary} Reply yes to confirm.");
        assert_eq!(
            EN.early_filed,
            "Filed — early access to {product} is registered for {email}. A confirmation is on its way."
        );
        assert_eq!(
            EN.early_failed,
            "I couldn't file the early-access request. Please try again in a moment."
        );
        assert_eq!(
            EN.generic_done,
            "Your {request} request is done. A confirmation is on its way by email."
        );
        assert_eq!(
            EN.gate_handoff,
            "I'm handing this over to a colleague, who will get back to you shortly."
        );
    }
}
