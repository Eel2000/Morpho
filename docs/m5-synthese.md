# Morpho — vues natives, plugins et générateur de plugins : synthèse

**État : tout validé le 2026-12-12, en attendant les premiers résultats.** Ce document résume `platform-views.md` et `plugin-generator.md`, qui font foi en cas d'écart. Seul l'ordre entre le générateur et le GPU (M6) reste à décider.

## Vue d'ensemble

Un développeur Morpho doit pouvoir tout faire en Rust, et réutiliser n'importe quelle bibliothèque Android ou iOS sans écrire de Kotlin ni de Swift. C'est la force que Morpho vise face aux autres frameworks.

Trois pièces y mènent, dans cet ordre :

1. **Les vues natives (M5).** Une carte, une WebView ou une pub s'affichent dans le layout de Morpho, sous son dessin, synchronisées image par image avec lui.
2. **Le canal des plugins (M5d).** Un seul chemin entre Rust et le natif : des appels, des événements, les callbacks du système, et un point d'entrée Rust commun aux deux plateformes.
3. **Le générateur de plugins.** On ajoute une bibliothèque native ; une commande génère le plugin (le Kotlin, le Swift et l'API Rust) dans le projet, comme une migration Entity Framework. Le développeur l'enregistre et l'utilise en Rust.

Le filon tient en une idée : à la racine, seul le compilateur de chaque plateforme atteint toute son API. Morpho génère donc du code natif que kotlinc et swiftc vérifient, et ne fait passer que des valeurs entre ce code et Rust.

## Les vues natives dans Morpho (M5)

Une vue native passe sous la surface de Morpho, qui laisse un trou transparent à sa place. Tout ce que Morpho dessine par-dessus (barre d'outils, bouton flottant, sheet, dialogue) s'affiche donc au-dessus de la vue native, sans couche supplémentaire.

**Le principe**

- Un nœud `platform_view("morpho.webview", params)` occupe une place dans le layout comme n'importe quelle vue.
- À chaque frame, Morpho efface ce rectangle (`DrawCmd::Hole`) et envoie la position de la vue native avec cette même frame.
- Un toucher que Morpho ne prend pas traverse jusqu'à la vue native : défiler une page web, déplacer une carte.
- La surface de Morpho ne devient translucide que tant qu'une vue native existe.

**La synchronisation, image par image**

Sans synchronisation, un défilement décale la vue et son trou d'une image : environ 16 px à 1 000 px/s et 60 Hz. La règle du cœur : les ops d'une frame partent avec elle et sont appliquées dans le même tour du thread principal.

| Plateforme | Comment la frame et les vues arrivent ensemble |
| --- | --- |
| Android 10 et plus | Tant qu'une vue native est à l'écran, Morpho dessine dans un `ImageReader` affiché par une simple `View`. La frame et les déplacements tombent dans le même buffer de fenêtre. C'est la technique de la composition hybride de Flutter, sans son coût, car Morpho dessine déjà sur le thread principal. |
| Android 8 et 9 | Le `SurfaceView` translucide reste, avec au plus une image de décalage. |
| iOS | Tant qu'une vue native existe, la frame va dans le `contents` d'un layer, sous forme d'`IOSurface`, dans la même `CATransaction` que les vues. Repli : un `CGImage`. |

`cargo xtask android|ios sync-check` mesure le résultat : il enregistre l'écran pendant des défilements et compte les images où la vue et son trou se décalent. Objectif : zéro.

**Les limites assumées**

- Pas de scrim ni de coins arrondis découpés sur la vue native côté Android.
- Une composition un peu plus coûteuse tant qu'une vue native est à l'écran.
- La caméra et la vidéo ne passent pas par là : en M6, leurs images deviennent des textures GPU dessinées par Morpho.

## Le canal des plugins (M5d)

Tout ce qui passe entre Rust et le natif emprunte un seul canal, le même pour chaque bibliothèque. C'est la fondation sur laquelle le générateur écrit.

| Pièce | Rôle |
| --- | --- |
| `MorphoPlugin` (Kotlin et Swift) | Une classe de base par plateforme : `onAttach` enregistre les vues natives, `onCall` répond aux appels, `reply` peut répondre plus tard depuis n'importe quel thread |
| `host_call` | Requête et réponse, typées avec `serde` : `host_call("messaging", "get_token", &()).await` |
| `host_events` | Ce que le système déclenche (un titre qui change, une position, un message reçu), sous forme de `Stream` Rust ; abandonner le stream désabonne |
| Cycle de vie | Les hôtes transmettent aux plugins `onActivityResult`, `onNewIntent`, pause, reprise, et côté iOS le jeton push, les URL ouvertes, l'arrière-plan |
| Point d'entrée Rust | `#[morpho::app]`, commun aux deux plateformes, qui reçoit les callbacks de l'`Activity` et de l'`AppDelegate` ; c'est là qu'on enregistre les plugins |
| Dépendances natives | Déclarées par l'app ou le plugin. Android passe par Gradle dès qu'il y en a ; iOS par un `Package.swift` généré et `xcodebuild` |

**Les garde-fous**

- **R8** : chaque plugin fournit ses règles, et xtask ajoute des `-keep` pour chaque plugin enregistré.
- **Tests** : le test host simule les réponses et les événements d'un plugin, sans téléphone.
- **Desktop** : un plugin sans implémentation desktop répond `Unsupported`, et l'aperçu continue de tourner.
- **Versions** : l'hôte vérifie au démarrage la version d'API de chaque plugin et affiche un message clair si elle ne correspond pas.

**Le premier risque à lever** : compiler un package Swift sans projet Xcode. Si l'essai échoue, Morpho générera un vrai projet Xcode pour les apps qui ont des packages Swift.

## Le générateur de plugins

Morpho génère des plugins, pas des bindings : une commande lit la bibliothèque et écrit, dans le projet, le Kotlin et le Swift qui l'appellent, plus une API Rust typée par-dessus.

**Pourquoi c'est la bonne porte**

| Porte vers la bibliothèque | Ce qu'elle atteint | Sa limite |
| --- | --- | --- |
| JNI (Android) | Toute classe Java ou Kotlin, par son nom | Sans types ; ignore `suspend`, les arguments par défaut ; R8 casse ce qu'il ne voit pas |
| Runtime Objective-C (iOS) | Toute méthode Objective-C | Rien de ce qui est en Swift pur |
| Compilateur de la plateforme (kotlinc, swiftc) | Tout, Swift pur, `suspend` et génériques compris | Il faut du code source dans ce langage |

Les bindings passent par les deux premières portes et doivent redécrire en Rust chaque type de la bibliothèque. Le générateur passe par la troisième, celle de tous les devs natifs.

**Ce que fait le développeur**

1. Il ajoute la bibliothèque :

```sh
cargo xtask plugin add messaging \
    --android com.google.firebase:firebase-messaging:24.1.0 --android-api FirebaseMessaging \
    --ios https://github.com/firebase/firebase-ios-sdk@11.0.0:FirebaseMessaging --ios-api Messaging
```

2. Il l'enregistre en Rust, dans le point d'entrée partagé :

```rust
#[morpho::app]
fn app() -> App {
    App::new(root).plugin(plugins::messaging::plugin())
}
```

3. Il l'utilise : `plugins::messaging::get_token().await?`.

**Ce qui est généré, et commité comme une migration**

| Fichier | Contenu |
| --- | --- |
| `plugin.toml` | Les bibliothèques, leurs versions, l'API choisie, les éléments ignorés et pourquoi |
| `api.snapshot.json` | L'API telle qu'elle a été lue, comme le ModelSnapshot d'Entity Framework |
| `mod.rs` | L'API Rust typée, au-dessus de `host_call` et `host_events` |
| `android/*.kt`, `ios/*.swift` | Le plugin natif qui appelle la bibliothèque |
| `custom/` | Les ajouts du développeur ; le générateur n'y touche jamais |

**Les formes d'API reconnues**

| Dans la bibliothèque | Côté Rust |
| --- | --- |
| Méthode qui renvoie une valeur | `async fn` |
| `Task` Play Services, `suspend`, completion handler, `async` Swift | `async fn` |
| Exception, `NSError`, `throws` | `Err(PluginError)` |
| Listener ou délégué | `Stream` ou closure |
| Objet réutilisé plus tard (session, lecteur) | `Handle<T>` opaque ; l'objet reste côté natif |
| Classe abstraite, composant système | Voir la section suivante |

Seules des valeurs (textes, nombres, listes, maps, data classes) et des handles traversent le canal. Le générateur ne tourne qu'avec `plugin add` et `plugin update` ; un build normal compile les fichiers commités, donc reste aussi rapide qu'aujourd'hui. Avec `plugin update`, git montre ce qui a changé dans l'API, comme une nouvelle migration.

## Classes abstraites, délégués et composants système

Les classes abstraites sont couvertes par deux mécanismes, selon qui crée l'objet : l'app, ou le système lui-même.

**Cas 1 : l'app crée l'objet et le passe à la bibliothèque**

Exemples : `LocationCallback`, `WebViewClient`, une interface Java, un protocole délégué iOS. Le générateur écrit la sous-classe ou la conformité en Kotlin ou en Swift, et chaque méthode appelle Rust selon sa forme :

| La méthode | Côté Rust |
| --- | --- |
| Ne renvoie rien (`onLocationResult`) | Un événement, reçu par un `Stream` ou une closure |
| Doit renvoyer une valeur tout de suite (`shouldOverrideUrlLoading`) | Une closure synchrone `Fn(Args) -> R + Send`, appelée sur le thread appelant |
| Reçoit un completion handler (fréquent sur iOS) | Une closure `async` ; le handler est appelé quand Rust répond |
| Aucune closure fournie | Le comportement par défaut de la bibliothèque |

```rust
let client = plugins::web::WebViewClient::new()
    .should_override_url_loading(|req| !req.url.starts_with("https://pay."));
```

**Cas 2 : le système crée le composant lui-même**

Exemples : `FirebaseMessagingService`, un `BroadcastReceiver`, un `ContentProvider`, un Worker. Android le crée d'après le manifest, parfois quand l'app est fermée : ni activité, ni UI, ni `App`. Le générateur écrit trois choses :

1. **La sous-classe,** qui transmet chaque méthode à Rust.
2. **Son entrée dans le manifest,** fusionnée au build.
3. **Un démarrage sans UI :** la sous-classe charge la bibliothèque native et lance le runtime Rust sans fenêtre, avec seulement l'exécuteur et les crates d'I/O (SQLite, HTTP, stockage).

Comme `App` n'existe pas encore à ce moment-là, les handlers sont enregistrés statiquement, à l'édition de liens :

```rust
#[morpho::handler(plugins::messaging::MessageReceived)]
async fn on_message(msg: plugins::messaging::RemoteMessage) {
    db().insert(&msg)?;
    notifications::show(&msg.title, &msg.body);
}
```

Si l'UI tourne déjà, le même handler s'exécute sur le runtime existant. Les limites de temps du système s'appliquent toujours : un travail long passe par un Worker.

**Sur iOS**, la plupart de ces cas sont des protocoles délégués sur des objets vivants pendant que l'app tourne, donc le cas 1 suffit. L'exception, ce sont les extensions d'app (Notification Service Extension) : elles tournent dans un autre processus et demandent leur propre petite cible liée à la bibliothèque Rust, qu'xtask générera plus tard.

**Ce qui reste ignoré** : les classes `final`, et les constructeurs ou méthodes qui ne correspondent à aucune forme. Chacun est listé dans `plugin.toml` avec la raison, et peut être complété à la main dans `custom/`.

## Feuille de route

M5 vient d'abord : elle pose les vues natives et le canal sur lequel le générateur écrit. Le générateur et le GPU (M6) viennent ensuite, dans un ordre encore à choisir.

| Étape | Contenu | Terminé quand |
| --- | --- | --- |
| M5a | Cœur des platform views | Tests du cœur |
| M5b | Hôte Android, synchronisation | `sync-check` à zéro sur l'A15 et le Note20 |
| M5c | Hôte iOS, synchronisation | `sync-check` à zéro sur le simulateur |
| M5d | Plugins et permissions ; essai SPM sans Xcode ; essai Firebase écrit à la main ; `#[morpho::app]` et démarrage sans UI | Un push reçu app fermée atteint le handler Rust |
| M5e | Plugin WebView | Page Web de la galerie sur les deux téléphones |
| Générateur | `plugin add` sur Android, puis iOS (Objective-C, puis Swift pur) ; `plugin update` et snapshot ; extensions d'app iOS | Firebase utilisé en Rust seul |
| M6 | Skia Ganesh sur GL et Metal, thread raster, synchro hors thread principal, caméra en textures GPU, flux d'analyse | Galerie sur GPU, page Caméra |

Les deux essais de M5d lèvent les risques du générateur avant d'écrire une ligne de générateur : un package Swift compilé sans projet Xcode, et un plugin Firebase écrit à la main, reçu même quand l'app est fermée, qui fige la forme du code généré.

## Décisions

Tout est validé le 2026-12-12, sauf l'ordre entre le générateur et M6.

| Sujet | Décision |
| --- | --- |
| Synchro Android | `ImageReader` dans la fenêtre sur Android 10+, `SurfaceView` translucide sur 8 et 9 |
| Synchro iOS | Frame dans le `contents` d'un layer (`IOSurface`), pas `presentsWithTransaction` |
| Règle du cœur | Les ops d'une frame partent avec elle, appliquées dans le même tour |
| Saisie | Touchers et clavier dans `MorphoRootLayout`, pour toutes les apps |
| Mesure | `sync-check` par enregistrement d'écran, dans M5b et M5c |
| Caméra | En M6, en textures GPU ; WebView comme premier plugin de M5 |
| Plugins iOS | Code natif des plugins en Swift, atteint par le runtime Objective-C |
| Canal | `host_call` typé par `serde`, `host_events`, cycle de vie transmis, règles R8, test host, version d'API |
| Approche | Générer des plugins, pas des bindings |
| Classes de l'app | Sous-classes et délégués générés : événements, closures synchrones, closures async |
| Composants système | Sous-classe, entrée de manifest, démarrage sans UI, `#[morpho::handler]` |
| Dépendances natives | Déclarées par l'app ou le plugin ; Gradle sur Android, `Package.swift` généré sur iOS |
| Fichiers générés | Commités dans `plugins/`, régénérés seulement par `plugin add` et `update` ; `custom/` au développeur |
| Frontière | Seulement des valeurs et des handles |
| Formes d'API | Un ensemble fixe ; le reste est listé comme ignoré, jamais deviné |
| Point d'entrée | `#[morpho::app]` partagé par Android et iOS |
| Premier pas | L'essai Firebase écrit à la main avant le générateur |
| Ordre | Générateur avant ou après le GPU (M6) : à décider |

## Pour et contre

Le bilan penche nettement pour : l'approche donne à Morpho un avantage que ni Flutter, ni MAUI, ni Kotlin Multiplatform n'offrent aujourd'hui, au prix d'une pièce d'outillage à maintenir.

**Pour**

- **Tout en Rust.** Le développeur ajoute une bibliothèque, enregistre le plugin et l'appelle en Rust ; il ne jongle plus entre trois langages.
- **Tout l'écosystème natif.** N'importe quelle bibliothèque Maven ou Swift Package, y compris les API en Swift pur, que Kotlin Multiplatform et les bindings n'atteignent pas.
- **Vérifié à la compilation.** kotlinc et swiftc contrôlent le code généré contre la vraie bibliothèque ; une API qui change casse le build, pas l'app en production.
- **Lisible et relu.** Les plugins générés sont des fichiers ordinaires dans `plugins/`, dans git ; une mise à jour de bibliothèque se relit comme une migration.
- **Builds rapides.** Le générateur ne tourne qu'à l'ajout ou à la mise à jour ; un build normal compile des fichiers déjà là.
- **Frontière stable et petite.** Les mêmes quelques messages pour toutes les bibliothèques ; aucun type de bibliothèque recopié en Rust.
- **Toujours une sortie.** `custom/` et le code natif à la main couvrent ce que le générateur ne sait pas faire.
- **Les vues natives vraiment intégrées.** Cartes, WebView et pubs dans le layout de Morpho, sous son dessin, sans décalage pendant le défilement.

**Contre**

- **Une pièce permanente à maintenir.** Le générateur doit suivre Kotlin, Swift, Gradle et SPM ; JNIgen chez Dart est développé depuis des années et change encore.
- **Un message par appel.** Plus lent qu'un appel direct ; sans importance pour un SDK, mais les chemins chauds (images de caméra, audio) demandent des plugins dédiés.
- **Des API par plateforme.** Quand Android et iOS diffèrent, l'API commune reste à écrire en Rust dans `custom/` ou dans une crate partagée.
- **Des formes non couvertes.** Génériques complexes, enums avec données, constructeurs exotiques : listés comme ignorés, à compléter à la main.
- **iOS sans projet Xcode reste un risque.** Si l'essai SPM échoue, il faudra générer des projets Xcode.
- **Les extensions d'app iOS** (notifications enrichies) demandent une cible séparée, plus tard.
- **Le démarrage sans UI** ajoute un mode de runtime de plus à tester, avec les limites de temps du système.
- **Les vues natives ont leurs limites :** pas de scrim ni de coins arrondis sur Android, et une composition un peu plus coûteuse tant qu'une vue native est à l'écran.
