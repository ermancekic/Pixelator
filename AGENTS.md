# Projektregeln

- `README.md` auf das Nötigste beschränken: Kurzbeschreibung, Feature-Stichpunkte, Voraussetzungen, Startbefehle, kurze MCP-Verbindungsanleitung und Links.
- Jedes Feature nur als kurzen Stichpunkt nennen. Keine ausführlichen Feature-Erklärungen oder Änderungsberichte aufnehmen.
- Nötige MCP-Befehle und Verbindungskonfiguration dürfen in der README stehen.
- Details bei Bedarf in `docs/` ablegen und aus der README nur knapp verlinken.
- `web/studio.css` ist das gemeinsame Design-System von Modelator, Pixelator und Sonator und bleibt in allen drei Repos bytegleich: in einem ändern, in die anderen beiden kopieren. App-Stylesheets nutzen seine Tokens statt fester Farben, Radien, Schatten oder Zeiten.
- Der Dienst ist Rust (`crates/`), der Editor TypeScript (`web/`). `web/core/` ist der TypeScript-Zwilling von `crates/engine` und dem Exportplan in `crates/render`, mit dem der Editor Vorschauen rechnet: Eine Verhaltensänderung kommt in beide Seiten, mit denselben Fehlermeldungen.
