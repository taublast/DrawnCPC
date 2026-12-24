# Language pages: writes web/fr, web/es, web/de index.html from web/index.html (same app and boot script,
# translated head and page text) and the hreflang links. Run again after changing web/index.html: python web-langs.py
import json, re, sys, os
web = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "web")
root = open(os.path.join(web, 'index.html'), encoding='utf-8').read()
base = 'https://cpc.drawnui.net/'
alts = '\n'.join(f'    <link rel="alternate" hreflang="{l}" href="{base}{p}" />' for l, p in
                 [('en', ''), ('fr', 'fr/'), ('es', 'es/'), ('de', 'de/'), ('x-default', '')])
L = {
'fr': dict(locale='fr_FR',
 title="Émulateur Amstrad CPC en ligne : jouer aux jeux CPC 6128 et 464",
 desc="Jouez aux jeux Amstrad CPC 6128 et 464 en ligne : émulateur dans votre navigateur, avec plus de 20 000 jeux, logiciels, démos et musiques à un clic. Disquettes qui sauvegardent, cassettes, joystick.",
 alt="DrawnCPC affiche un coucher de soleil en BASIC en mode 0, clavier du CPC 6128 dessiné en dessous",
 names=["Émulateur Amstrad CPC en ligne", "Émulateur Amstrad CPC 6128", "Émulateur Amstrad CPC 464", "Jeux Amstrad en ligne"],
 features=["Plus de 20 000 jeux, démos et musiques Amstrad CPC d'Internet Archive, CPC-Power, Genesis8bit et pouet.net", "Démarrage automatique des disquettes et cassettes", "Vos propres fichiers DSK, CDT, TZX et ZIP", "Disquettes qui gardent sauvegardes et meilleurs scores", "Clavier du CPC 6128 à l'écran, joystick sur les touches de votre choix", "Puce sonore AY, bruits du lecteur de disquette et lecteur de musique YM", "Débogueur, éditeur hexadécimal, carte mémoire, désassembleur et listing BASIC"],
 about="""<h1>Émulateur Amstrad CPC en ligne</h1>
      <p>Jouez aux jeux Amstrad CPC en ligne, dans votre navigateur : DrawnCPC est un émulateur Amstrad CPC 6128 et 464 avec un catalogue de plus de 20 000 jeux, démos et musiques, à un clic. Rien à installer, aucune ROM à chercher.</p>
      <h2>Jeux, logiciels, démos et musiques Amstrad</h2>
      <p>Les jeux et logiciels Amstrad dans un seul catalogue : jeux d'arcade, aventures, réflexion, utilitaires, outils de programmation, démos, disquettes musicales et magazines pour les Amstrad CPC 464, 664 et 6128, à chercher par titre, auteur et genre. Choisissez un titre et il démarre ici, dans le navigateur.</p>
      <h2>Jouer aux jeux CPC dans votre navigateur</h2>
      <ul>
        <li>Catalogue avec jaquettes et recherche : la bibliothèque CPC d'Internet Archive, CPC-Power, Genesis8bit et pouet.net.</li>
        <li>Démarrage automatique : Play tape pour vous la commande qui lance chaque disquette ou cassette.</li>
        <li>Vos propres disquettes et cassettes : DSK, CDT, TZX ou ZIP.</li>
        <li>Des disquettes qui sauvegardent : SAVE, meilleurs scores et disquettes formatées sont conservés.</li>
        <li>Les cassettes se chargent en temps réel, comme sur la vraie machine.</li>
        <li>CPC 6128 ou 464, français (AZERTY) ou anglais (QWERTY), touches à votre goût, clavier du 6128 à l'écran, téléphones et tablettes compris.</li>
        <li>Joystick sur les touches de votre choix.</li>
        <li>Puce sonore AY, bruits du lecteur de disquette et lecteur de musique YM.</li>
        <li>Outils de débogage : Hard Pause, débogueur, éditeur hexadécimal, carte mémoire, désassembleur et listing BASIC.</li>
      </ul>
      <h2>Questions</h2>
      <h3>Comment jouer aux jeux Amstrad CPC en ligne ?</h3>
      <p>Appuyez sur le bouton nuage, cherchez dans le catalogue et appuyez sur Play : le jeu se télécharge, entre dans le lecteur A et démarre tout seul.</p>
      <h3>Où trouver des jeux et logiciels Amstrad ?</h3>
      <p>Dans le catalogue derrière le bouton nuage : jeux, logiciels, utilitaires, démos et musiques Amstrad CPC d'Internet Archive, CPC-Power, Genesis8bit et pouet.net, plus de 20 000 titres avec jaquettes et recherche.</p>
      <h3>Quel Amstrad CPC l'émulateur fait-il tourner ?</h3>
      <p>Un Amstrad CPC 6128 avec 128 Ko et le BASIC 1.1, ou un CPC 464 avec 64 Ko et le BASIC 1.0, français (AZERTY) ou anglais (QWERTY), avec AMSDOS, le lecteur de disquette et le lecteur de cassette.</p>
      <h3>Puis-je charger mes propres fichiers DSK, CDT ou TZX ?</h3>
      <p>Oui : Fichier, Insérer disquette ou cassette accepte les images disque DSK, les cassettes CDT et TZX, ou un ZIP qui en contient une.</p>
      <h3>Est-ce que ça marche sur téléphone et tablette ?</h3>
      <p>Oui : le clavier du CPC 6128 s'affiche à l'écran pour le tactile, et le menu s'ouvre en panneau latéral sur les petits écrans.</p>
      <h3>Existe-t-il une version pour ordinateur ?</h3>
      <p>Oui : le même émulateur tourne en application pour Windows et macOS, à télécharger depuis <a href="https://github.com/taublast/DrawnCPC">sa page GitHub</a>.</p>
      <p>Interface dessinée avec DrawnUI for Rust. Amstrad autorise la distribution des ROM du CPC avec les émulateurs.</p>
      <p>Tous les titres Amstrad CPC de A à Z : <a href="/links/">le catalogue complet</a> (en anglais).</p>
      <h2>Catalogue et droits</h2>
      <p>DrawnCPC n'héberge aucune image de disquette ni de cassette. Son catalogue montre les titres, descriptions et images tels que les publient Internet Archive, CPC-Power, Genesis8bit et pouet.net, avec des liens vers eux. Play charge chaque disquette directement depuis sa source dans votre navigateur. Les noms et marques appartiennent à leurs propriétaires. Vous détenez les droits d'un titre et voulez qu'il quitte le catalogue ? Écrivez à <a href="mailto:support@drawnui.net">support@drawnui.net</a> et nous le retirons.</p>
      <h2>Besoin d'une app ?</h2>
      <p>Je crée des apps multiplateformes pour ordinateur, mobile et web : <a href="https://taublast.github.io/about/">Contact</a></p>"""),
'es': dict(locale='es_ES',
 title="Emulador Amstrad CPC online: juegos y programas en tu navegador",
 desc="Juega a juegos de Amstrad CPC 6128 y 464 online: emulador en tu navegador con más de 20.000 juegos, programas, demos y música a un clic. Discos que guardan, cintas, joystick.",
 alt="DrawnCPC muestra una puesta de sol en BASIC en modo 0, con el teclado del CPC 6128 dibujado debajo",
 names=["Emulador Amstrad CPC online", "Emulador Amstrad CPC 6128", "Emulador Amstrad CPC 464", "Juegos de Amstrad online"],
 features=["Más de 20.000 juegos, demos y música de Amstrad CPC de Internet Archive, CPC-Power, Genesis8bit y pouet.net", "Arranque automático de discos y cintas", "Tus propios archivos DSK, CDT, TZX y ZIP", "Discos que conservan partidas guardadas y récords", "Teclado del CPC 6128 en pantalla, joystick en las teclas que quieras", "Chip de sonido AY, sonidos de la disquetera y reproductor de música YM", "Depurador, editor hexadecimal, mapa de memoria, desensamblador y listado BASIC"],
 about="""<h1>Emulador Amstrad CPC online</h1>
      <p>Juega a juegos de Amstrad CPC online, en tu navegador: DrawnCPC es un emulador de Amstrad CPC 6128 y 464 con un catálogo de más de 20.000 juegos, demos y música, a un clic. Sin instalar nada y sin buscar ROMs.</p>
      <h2>Juegos, programas, demos y música de Amstrad</h2>
      <p>Juegos y programas de Amstrad en un solo catálogo: arcade, aventuras, puzles, utilidades, herramientas de programación, demos, discos de música y revistas para los Amstrad CPC 464, 664 y 6128, con búsqueda por título, autor y tipo. Elige uno y se ejecuta aquí mismo, en el navegador.</p>
      <h2>Jugar a juegos de CPC en el navegador</h2>
      <ul>
        <li>Catálogo con carátulas y búsqueda: la biblioteca CPC de Internet Archive, CPC-Power, Genesis8bit y pouet.net.</li>
        <li>Arranque automático: Play escribe por ti el comando que inicia cada disco o cinta.</li>
        <li>Tus propios discos y cintas: DSK, CDT, TZX o ZIP.</li>
        <li>Discos que guardan: SAVE, récords y discos formateados se conservan.</li>
        <li>Las cintas cargan en tiempo real, como en el equipo original.</li>
        <li>CPC 6128 o 464, inglés (QWERTY) o francés (AZERTY), teclas a tu gusto, teclado del 6128 en pantalla, también en móviles y tabletas.</li>
        <li>Joystick en las teclas que quieras.</li>
        <li>Chip de sonido AY, sonidos de la disquetera y reproductor de música YM.</li>
        <li>Herramientas de depuración: Hard Pause, depurador, editor hexadecimal, mapa de memoria, desensamblador y listado BASIC.</li>
      </ul>
      <h2>Preguntas</h2>
      <h3>¿Cómo juego a juegos de Amstrad CPC online?</h3>
      <p>Pulsa el botón de la nube, busca en el catálogo y pulsa Play: el juego se descarga, entra en la unidad A y arranca solo.</p>
      <h3>¿Dónde encuentro juegos y programas de Amstrad?</h3>
      <p>En el catálogo tras el botón de la nube: juegos, programas, utilidades, demos y música de Amstrad CPC de Internet Archive, CPC-Power, Genesis8bit y pouet.net, más de 20.000 títulos con carátulas y búsqueda.</p>
      <h3>¿Qué Amstrad CPC emula?</h3>
      <p>Un Amstrad CPC 6128 con 128 KB y BASIC 1.1, o un CPC 464 con 64 KB y BASIC 1.0, inglés (QWERTY) o francés (AZERTY), con AMSDOS, la disquetera y el lector de cintas.</p>
      <h3>¿Puedo cargar mis propios archivos DSK, CDT o TZX?</h3>
      <p>Sí: Archivo, Insertar disco o cinta admite imágenes de disco DSK, cintas CDT y TZX, o un ZIP que contenga una.</p>
      <h3>¿Funciona en móviles y tabletas?</h3>
      <p>Sí: el teclado del CPC 6128 aparece en pantalla para el táctil, y el menú se abre como panel lateral en pantallas estrechas.</p>
      <h3>¿Hay versión de escritorio?</h3>
      <p>Sí: el mismo emulador funciona como aplicación para Windows y macOS, desde <a href="https://github.com/taublast/DrawnCPC">su página de GitHub</a>.</p>
      <p>Interfaz dibujada con DrawnUI for Rust. Amstrad permite distribuir las ROM del CPC con los emuladores.</p>
      <p>Todos los títulos de Amstrad CPC de la A a la Z: <a href="/links/">el catálogo completo</a> (en inglés).</p>
      <h2>Catálogo y derechos</h2>
      <p>DrawnCPC no aloja imágenes de discos ni de cintas. Su catálogo muestra títulos, descripciones e imágenes tal como los publican Internet Archive, CPC-Power, Genesis8bit y pouet.net, con enlaces a ellos. Play carga cada disco directamente desde su origen en tu navegador. Los nombres y las marcas pertenecen a sus dueños. ¿Tienes los derechos de un título y quieres que salga del catálogo? Escribe a <a href="mailto:support@drawnui.net">support@drawnui.net</a> y lo quitamos.</p>
      <h2>¿Necesitas una app?</h2>
      <p>Creo apps multiplataforma para escritorio, móvil y web: <a href="https://taublast.github.io/about/">Contacto</a></p>"""),
'de': dict(locale='de_DE',
 title="Amstrad und Schneider CPC Emulator online: Spiele im Browser",
 desc="Amstrad- und Schneider-CPC-6128- und -464-Spiele online spielen: Emulator im Browser mit über 20.000 Spielen, Programmen, Demos und Musik, einen Klick entfernt. Disketten, die speichern, Kassetten, Joystick.",
 alt="DrawnCPC zeigt einen BASIC-Sonnenuntergang in Mode 0, darunter die gezeichnete Tastatur des CPC 6128",
 names=["Amstrad CPC Emulator online", "Amstrad CPC 6128 Emulator", "Amstrad CPC 464 Emulator", "Schneider CPC Emulator", "CPC-Spiele online"],
 features=["Über 20.000 Spiele, Demos und Musiktitel für den CPC aus Internet Archive, CPC-Power, Genesis8bit und pouet.net", "Autostart von Disketten und Kassetten", "Eigene DSK-, CDT-, TZX- und ZIP-Dateien", "Disketten, die Spielstände und Highscores behalten", "CPC-6128-Tastatur auf dem Bildschirm, Joystick auf beliebigen Tasten", "AY-Soundchip, Laufwerksgeräusche und YM-Musikplayer", "Debugger, Hex-Editor, Speicherkarte, Disassembler und BASIC-Listing"],
 about="""<h1>Amstrad CPC Emulator online (Schneider CPC)</h1>
      <p>Spiele für den Amstrad CPC, in Deutschland als Schneider CPC bekannt, online im Browser spielen: DrawnCPC ist ein CPC-6128- und CPC-464-Emulator mit einem Katalog von über 20.000 Spielen, Demos und Musiktiteln, einen Klick entfernt. Keine Installation, keine ROM-Dateien suchen.</p>
      <h2>Spiele, Programme, Demos und Musik für den CPC</h2>
      <p>Spiele und Programme für Amstrad und Schneider CPC in einem Katalog: Arcade-Spiele, Adventures, Denkspiele, Hilfsprogramme, Programmierwerkzeuge, Demos, Musikdisketten und Magazine für CPC 464, 664 und 6128, durchsuchbar nach Titel, Autor und Art. Titel wählen, und er läuft gleich hier im Browser.</p>
      <h2>CPC-Spiele im Browser spielen</h2>
      <ul>
        <li>Katalog mit Covern und Suche: die CPC-Bibliothek des Internet Archive, CPC-Power, Genesis8bit und pouet.net.</li>
        <li>Autostart: Play tippt für dich den Befehl, der jede Diskette oder Kassette startet.</li>
        <li>Eigene Disketten und Kassetten: DSK, CDT, TZX oder ZIP.</li>
        <li>Disketten, die speichern: SAVE, Highscores und formatierte Disketten bleiben erhalten.</li>
        <li>Kassetten laden in Echtzeit, wie auf der echten Hardware.</li>
        <li>CPC 6128 oder 464, englisch (QWERTY) oder französisch (AZERTY), Tasten nach Wunsch, 6128-Tastatur auf dem Bildschirm, auch auf Handys und Tablets.</li>
        <li>Joystick auf beliebigen Tasten.</li>
        <li>AY-Soundchip, Laufwerksgeräusche und YM-Musikplayer.</li>
        <li>Debug-Werkzeuge: Hard Pause, Debugger, Hex-Editor, Speicherkarte, Disassembler und BASIC-Listing.</li>
      </ul>
      <h2>Fragen</h2>
      <h3>Wie spiele ich Amstrad-CPC-Spiele online?</h3>
      <p>Drück den Wolken-Knopf, such im Katalog und drück Play: Das Spiel wird geladen, kommt in Laufwerk A und startet von selbst.</p>
      <h3>Wo finde ich Spiele und Programme für den Amstrad oder Schneider CPC?</h3>
      <p>Im Katalog hinter dem Wolken-Knopf: Spiele, Programme, Hilfsprogramme, Demos und Musik für den CPC aus Internet Archive, CPC-Power, Genesis8bit und pouet.net, über 20.000 Titel mit Covern und Suche.</p>
      <h3>Welchen CPC emuliert DrawnCPC?</h3>
      <p>Einen Amstrad CPC 6128 mit 128 KB und BASIC 1.1 oder einen CPC 464 mit 64 KB und BASIC 1.0, englisch (QWERTY) oder französisch (AZERTY), mit AMSDOS, Diskettenlaufwerk und Kassettenrekorder.</p>
      <h3>Kann ich eigene DSK-, CDT- oder TZX-Dateien laden?</h3>
      <p>Ja: Datei, Diskette oder Kassette einlegen nimmt DSK-Diskettenabbilder, CDT- und TZX-Kassetten oder ein ZIP mit einer davon.</p>
      <h3>Läuft es auf Handys und Tablets?</h3>
      <p>Ja: Die Tastatur des CPC 6128 erscheint für Touch auf dem Bildschirm, und das Menü öffnet sich auf schmalen Bildschirmen als Seitenleiste.</p>
      <h3>Gibt es eine Desktop-Version?</h3>
      <p>Ja: Derselbe Emulator läuft als App für Windows und macOS, zum Download auf <a href="https://github.com/taublast/DrawnCPC">seiner GitHub-Seite</a>.</p>
      <p>Oberfläche gezeichnet mit DrawnUI for Rust. Amstrad erlaubt, die CPC-ROMs mit Emulatoren weiterzugeben.</p>
      <p>Alle Amstrad-CPC-Titel von A bis Z: <a href="/links/">der ganze Katalog</a> (auf Englisch).</p>
      <h2>Katalog und Rechte</h2>
      <p>DrawnCPC hostet keine Disketten- oder Kassettenabbilder. Der Katalog zeigt Titel, Beschreibungen und Bilder so, wie Internet Archive, CPC-Power, Genesis8bit und pouet.net sie veröffentlichen, mit Links dorthin. Play lädt jede Diskette direkt von ihrer Quelle in deinen Browser. Namen und Marken gehören ihren Inhabern. Du hast die Rechte an einem Titel und willst ihn aus dem Katalog haben? Schreib an <a href="mailto:support@drawnui.net">support@drawnui.net</a>, und wir entfernen ihn.</p>
      <h2>Brauchst du eine App?</h2>
      <p>Ich entwickle plattformübergreifende Apps für Desktop, Mobilgeräte und Web: <a href="https://taublast.github.io/about/">Kontakt</a></p>"""),
}
# Root page: hreflang after the canonical, once.
canon = '    <link rel="canonical" href="https://cpc.drawnui.net/" />'
assert root.count(canon) == 1
if 'hreflang' not in root:
    root = root.replace(canon, canon + '\n' + alts)
    open(os.path.join(web, 'index.html'), 'w', encoding='utf-8', newline='').write(root)
esc = lambda s: s.replace('&', '&amp;').replace('"', '&quot;')
for lang, d in L.items():
    url = f'{base}{lang}/'
    ld = {"@context": "https://schema.org", "@type": "SoftwareApplication", "name": "DrawnCPC", "inLanguage": lang,
          "alternateName": d['names'], "description": d['desc'], "applicationCategory": "GameApplication",
          "applicationSubCategory": "Emulator", "operatingSystem": "Web browser, Windows, macOS, Linux",
          "browserRequirements": "Requires a browser with WebAssembly and WebGL", "url": url,
          "image": "https://cpc.drawnui.net/og.jpg?v=1021", "sameAs": "https://github.com/taublast/DrawnCPC",
          "featureList": d['features'], "author": {"@type": "Person", "name": "Nick Kovalsky"}}
    head = f'''<title>{d['title']}</title>
    <meta name="description" content="{esc(d['desc'])}" />
    <link rel="canonical" href="{url}" />
{alts}
    <meta name="theme-color" content="#121218" />
    <link rel="icon" href="favicon.ico" />
    <link rel="apple-touch-icon" href="apple-touch-icon.png" />
    <meta property="og:type" content="website" />
    <meta property="og:site_name" content="DrawnCPC" />
    <meta property="og:locale" content="{d['locale']}" />
    <meta property="og:url" content="{url}" />
    <meta property="og:title" content="{esc(d['title'])}" />
    <meta property="og:description" content="{esc(d['desc'])}" />
    <meta property="og:image" content="https://cpc.drawnui.net/og.jpg?v=1021" />
    <meta property="og:image:width" content="1200" />
    <meta property="og:image:height" content="630" />
    <meta property="og:image:alt" content="{esc(d['alt'])}" />
    <meta name="twitter:card" content="summary_large_image" />
    <meta name="twitter:title" content="{esc(d['title'])}" />
    <meta name="twitter:description" content="{esc(d['desc'])}" />
    <meta name="twitter:image" content="https://cpc.drawnui.net/og.jpg?v=1021" />
    <meta name="twitter:image:alt" content="{esc(d['alt'])}" />
    <script type="application/ld+json">
      {json.dumps(ld, ensure_ascii=False)}
    </script>'''
    page = re.sub(r'(?s)<title>.*?</script>', lambda m: head, root, count=1)
    page = re.sub(r'(?s)(<div class="about">\s*).*?(\s*</div>)', lambda m: m.group(1) + d['about'] + m.group(2), page, count=1)
    page = page.replace('<html lang="en">', f'<html lang="{lang}">', 1)
    page = page.replace('<meta charset="utf-8" />', '<meta charset="utf-8" />\n    <base href="/" />', 1)
    assert page.count('<base href="/" />') == 1 and f'<html lang="{lang}">' in page and d['about'][:20] in page
    os.makedirs(os.path.join(web, lang), exist_ok=True)
    open(os.path.join(web, lang, 'index.html'), 'w', encoding='utf-8', newline='').write(page)
    print(lang, len(page), len(d['title']), len(d['desc']))
