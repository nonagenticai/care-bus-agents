# Admin/console translation glossary

Product terms and their established renderings. Use these consistently in
`locales/<lang>.ts`. Brands and technical names stay untranslated: **Care Bus**, **Laya**,
**MCP**, **RAG**, **Telegram**, **WhatsApp**, **Slack**, **Teams**, **Keycloak**, **MinIO**,
**Postgres**, **OpenAI**, **Anthropic**; class and stream names in code stay as they are.

| English         | pl                 | de              | fr                        | es                         | nl               | ar           | he          |
| --------------- | ------------------ | --------------- | ------------------------- | -------------------------- | ---------------- | ------------ | ----------- |
| tenant          | dzierżawa          | Mandant         | locataire                 | inquilino                  | tenant           | مستأجر       | דייר        |
| job             | zadanie            | Job             | tâche                     | tarea                      | taak             | مهمة         | משימה       |
| case            | sprawa             | Fall            | cas                       | caso                       | zaak             | حالة         | מקרה        |
| source          | źródło             | Quelle          | source                    | fuente                     | bron             | مصدر         | מקור        |
| store           | magazyn            | Speicher        | stockage                  | almacén                    | opslag           | مخزن         | מאגר        |
| knowledge store | magazyn wiedzy     | Wissensspeicher | stockage de connaissances | almacén de conocimiento    | kennisopslag     | مخزن المعرفة | מאגר ידע    |
| provider        | dostawca           | Anbieter        | fournisseur               | proveedor                  | provider         | مزوّد         | ספק         |
| gate            | bramka             | Gate            | porte                     | puerta                     | poort            | بوابة        | שער         |
| bus             | magistrala         | Bus             | bus                       | bus                        | bus              | ناقل         | אפיק        |
| handover        | przekazanie        | Übergabe        | transfert                 | traspaso                   | overdracht       | تحويل        | העברה       |
| refinement      | udoskonalenie      | Verfeinerung    | affinage                  | refinamiento               | verfijning       | تحسين        | עידון       |
| request type    | typ zgłoszenia     | Anfragetyp      | type de demande           | tipo de solicitud          | aanvraagtype     | نوع الطلب    | סוג בקשה    |
| onboarding      | wdrażanie          | Onboarding      | intégration               | incorporación              | onboarding       | التهيئة      | קליטה       |
| procedure       | procedura          | Prozedur        | procédure                 | procedimiento              | procedure        | إجراء        | נוהל        |
| ontology        | ontologia          | Ontologie       | ontologie                 | ontología                  | ontologie        | أنطولوجيا    | אונטולוגיה  |
| space           | przestrzeń         | Bereich         | espace                    | espacio                    | ruimte           | مساحة        | מרחב        |
| research run    | przebieg badania   | Recherche-Lauf  | exécution de recherche    | ejecución de investigación | onderzoeksrun    | جولة بحث     | ריצת מחקר   |
| citation marker | znacznik cytowania | Zitatmarker     | marqueur de citation      | marcador de cita           | citatiemarkering | علامة اقتباس | סמן ציטוט   |
| dead letter     | martwa litera      | Dead Letter     | lettre morte              | carta muerta               | dead letter      | رسالة ميتة   | מכתב מת     |
| audit log       | dziennik audytu    | Audit-Protokoll | journal d'audit           | registro de auditoría      | auditlogboek     | سجل التدقيق  | יומן ביקורת |
| playground      | plac zabaw         | Playground      | bac à sable               | área de pruebas            | speeltuin        | ساحة تجربة   | מגרש משחקים |

Rules: keep `{placeholders}` unchanged; keep the English punctuation style of the target
language; when a term has no settled equivalent, prefer the loanword the product's users see in
the API/URLs (e.g. `store`, `bus`, `gate`) over an invented translation. The English text in
`en/` is the source; a translation must not add or drop a placeholder.
