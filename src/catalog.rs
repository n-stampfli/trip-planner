pub fn templates(code: &str) -> (&str, &str) {
    match code {
        "no_connection" => (
            "No connection found from {a} to {b} for this time. This can be the last service of the night, or the \
                stay is too long for today's timetable.",
            "Keine Verbindung von {a} nach {b} zu dieser Zeit gefunden. Vielleicht ist es die letzte Fahrt des \
                Tages, oder der Aufenthalt ist zu lang für den heutigen Fahrplan.",
        ),
        "nearest_alt" => (
            "Nearest alternative: next morning at {time} (tomorrow).",
            "Nächste Möglichkeit: am nächsten Morgen um {time} (morgen).",
        ),
        "stay_short" => (
            "Stop {place}: you asked {asked} min, you only get {got} min.",
            "Halt {place}: Du wolltest {asked} Min., bekommst aber nur {got} Min.",
        ),
        "walk_short" => (
            "Stop {place}: you wanted {wanted} min to walk each way, but you only have {got} min. Is that OK for \
                you?",
            "Halt {place}: Du wolltest {wanted} Min. Gehzeit pro Weg, hast aber nur {got} Min. Ist das für dich \
                in Ordnung?",
        ),
        "stay_long" => (
            "Stop {place}: you get {got} min (asked {asked}); the next fitting connection comes later.",
            "Halt {place}: Du hast {got} Min. (gewünscht {asked}); die nächste passende Verbindung fährt später.",
        ),
        "fixed_missed" => (
            "Stop {place}: arrival {arr} is after the fixed time {fixed}.",
            "Halt {place}: Die Ankunft um {arr} ist nach der festen Zeit {fixed}.",
        ),
        "deadline_missed" => (
            "Arrival {arr} is after your deadline {deadline}.",
            "Die Ankunft um {arr} ist nach deiner Frist {deadline}.",
        ),
        "start_early" => (
            "The first departure {dep} is before {after}.",
            "Die erste Abfahrt um {dep} ist vor {after}.",
        ),
        "transfer_impossible" => (
            "Impossible transfer at {stop} ({min} min).",
            "Unmögliches Umsteigen in {stop} ({min} Min.).",
        ),
        "transfer_tight" => (
            "Tight transfer at {stop}: {min} min (you wanted at least {wanted}).",
            "Knappes Umsteigen in {stop}: {min} Min. (du wolltest mindestens {wanted}).",
        ),
        "late" => (
            "{line} from {stop} is running {min} min late.",
            "{line} ab {stop} ist {min} Min. verspätet.",
        ),
        "after_midnight" => (
            "The trip ends after midnight.",
            "Die Reise endet nach Mitternacht.",
        ),
        "disruption" => (
            "Disruption notice: {text}",
            "Störungsmeldung: {text}",
        ),
        "key_missing" => (
            "No API key found. Open the file .env in the project folder and put your token after OJP_API_KEY= (no \
                quotes, no spaces), then save it.",
            "Kein API-Schlüssel gefunden. Öffne die Datei .env im Projektordner und füge deinen Schlüssel nach \
                OJP_API_KEY= ein (ohne Anführungszeichen und Leerzeichen), dann speichere sie.",
        ),
        "auth_rejected" => (
            "OJP rejected the key (HTTP {code}). Check that the token in .env is complete, and that your \
                application is subscribed to OJP 2.0 in the API Manager.",
            "OJP hat den Schlüssel abgelehnt (HTTP {code}). Prüfe, ob der Schlüssel in .env vollständig ist und \
                ob deine Anwendung im API Manager für OJP 2.0 abonniert ist.",
        ),
        "answer_too_large" => (
            "Timetable answer too large. Please try a shorter route.",
            "Die Fahrplanantwort ist zu gross. Bitte versuche eine kürzere Strecke.",
        ),
        "provider_busy" => (
            "Timetable busy, another plan is running. Please try again shortly.",
            "Fahrplan ausgelastet, eine andere Planung läuft. Bitte versuche es gleich noch einmal.",
        ),
        "request_timeout" => (
            "The timetable request timed out. Please try again.",
            "Die Fahrplananfrage hat zu lange gedauert. Bitte versuche es erneut.",
        ),
        "net_ojp" => (
            "Could not reach OJP (network problem or timeout): {kind}",
            "OJP ist nicht erreichbar (Netzwerkproblem oder Zeitüberschreitung): {kind}",
        ),
        "busy_ojp" => (
            "OJP is busy or failing (HTTP {code}). Try again in a minute.",
            "OJP ist überlastet oder gestört (HTTP {code}). Versuch es in einer Minute nochmals.",
        ),
        "unexpected_ojp" => (
            "Unexpected answer from OJP (HTTP {code}): {body}",
            "Unerwartete Antwort von OJP (HTTP {code}): {body}",
        ),
        "bad_xml" => (
            "The answer from OJP was not valid XML: {detail}",
            "Die Antwort von OJP war kein gültiges XML: {detail}",
        ),
        "ojp_error" => (
            "OJP reported an error: {detail}",
            "OJP meldet einen Fehler: {detail}",
        ),
        "contact_missing" => (
            "Transitous asks every app to send a contact (e-mail or website) in its User-Agent. Add a line \
                TRANSITOUS_CONTACT=... to the file .env (your choice what to put there; it is only sent to \
                Transitous), then try again.",
            "Transitous möchte von jeder App einen Kontakt (E-Mail oder Website) im User-Agent. Füge der Datei \
                .env eine Zeile TRANSITOUS_CONTACT=... hinzu (was du einträgst, bestimmst du; es wird nur an \
                Transitous gesendet) und versuch es nochmals.",
        ),
        "daily_limit" => (
            "Stopped: {count} route requests to Transitous today. They ask projects to stay below about {limit} \
                per day (or to talk to the maintainers first). Try again tomorrow, or raise \
                TRANSITOUS_DAILY_LIMIT in .env after agreeing with them.",
            "Gestoppt: Heute schon {count} Routenabfragen an Transitous. Sie bitten Projekte, unter etwa {limit} \
                pro Tag zu bleiben (oder vorher mit den Betreibern zu sprechen). Versuch es morgen nochmals oder \
                erhöhe TRANSITOUS_DAILY_LIMIT in .env, nachdem du dich mit ihnen abgesprochen hast.",
        ),
        "net_motis" => (
            "Could not reach Transitous (network problem or timeout): {kind}",
            "Transitous ist nicht erreichbar (Netzwerkproblem oder Zeitüberschreitung): {kind}",
        ),
        "busy_motis" => (
            "Transitous is busy or failing (HTTP {code}). Try again later.",
            "Transitous ist überlastet oder gestört (HTTP {code}). Versuch es später nochmals.",
        ),
        "http_motis" => (
            "Transitous answered HTTP {code}.",
            "Transitous antwortete mit HTTP {code}.",
        ),
        "http_motis_msg" => (
            "Transitous answered HTTP {code}: {detail}",
            "Transitous antwortete mit HTTP {code}: {detail}",
        ),
        "bad_json_motis" => (
            "The answer from Transitous was not valid JSON.",
            "Die Antwort von Transitous war kein gültiges JSON.",
        ),
        "no_coords" => (
            "No coordinates or stop id for \"{name}\".",
            "Keine Koordinaten oder Haltestellen-ID für «{name}».",
        ),
        "motis_unknown" => (
            "Transitous does not know \"{name}\".",
            "Transitous kennt «{name}» nicht.",
        ),
        "place_not_found" => (
            "No place found for \"{text}\". Try a more exact name, e.g. \"Bern, Bahnhof\".",
            "Kein Ort gefunden für «{text}». Versuch einen genaueren Namen, z. B. «Bern, Bahnhof».",
        ),
        "too_many_free" => (
            "Too many free stops to reorder ({n}); the limit is {limit}.",
            "Zu viele freie Halte zum Umsortieren ({n}); das Limit ist {limit}.",
        ),
        "time_format" => (
            "\"{field}\" must look like \"08:30\", got {got}",
            "«{field}» muss so aussehen: «08:30», gefunden: {got}",
        ),
        "spec_missing" => (
            "Trip file is missing '{field}'",
            "In der Reisedatei fehlt «{field}»",
        ),
        "date_format" => (
            "\"date\" must look like 2026-11-15, got {got}",
            "«date» muss so aussehen: 2026-11-15, gefunden: {got}",
        ),
        "stop_no_place_file" => (
            "Stop {n} has no 'place'",
            "Halt {n} hat keinen «place»",
        ),
        "spec_mapping" => (
            "Trip file must contain a mapping (date, start, stops, end).",
            "Die Reisedatei muss eine Zuordnung enthalten (date, start, stops, end).",
        ),
        "need_json" => (
            "Send the trip as a JSON object.",
            "Sende die Reise als JSON-Objekt.",
        ),
        "need_place_start" => (
            "Please enter a place for the start.",
            "Bitte gib einen Ort für den Start an.",
        ),
        "need_place_end" => (
            "Please enter a place for the end.",
            "Bitte gib einen Ort für das Ziel an.",
        ),
        "max_stops" => (
            "At most {n} stops.",
            "Höchstens {n} Halte.",
        ),
        "stop_no_place" => (
            "Stop {n} has no place.",
            "Halt {n} hat keinen Ort.",
        ),
        "check_numbers" => (
            "Please check the numbers in the form ({detail}).",
            "Bitte prüfe die Zahlen im Formular ({detail}).",
        ),
        "need_time" => (
            "Give either \"depart after\" at the start or \"arrive by\" at the end.",
            "Gib entweder «Abfahrt ab» am Start oder «Ankunft bis» am Ziel an.",
        ),
        "no_ics" => (
            "No calendar file for this plan. Plan the trip again.",
            "Für diese Reise gibt es keine Kalenderdatei. Plane die Reise nochmals.",
        ),
        "plan_again" => (
            "Plan the trip again.",
            "Plane die Reise nochmals.",
        ),
        "trip_not_found" => (
            "Trip file not found.",
            "Reisedatei nicht gefunden.",
        ),
        "trip_unreadable" => (
            "Could not read {name}: {detail}",
            "«{name}» konnte nicht gelesen werden: {detail}",
        ),
        "bad_name" => (
            "Please name the trip with letters, digits, spaces, - or _ (at most 60 characters).",
            "Bitte nenne die Reise mit Buchstaben, Ziffern, Leerzeichen, - oder _ (höchstens 60 Zeichen).",
        ),
        "exists" => (
            "A trip called \"{name}\" already exists.",
            "Eine Reise namens «{name}» gibt es schon.",
        ),
        _ => (code, code),
    }
}
