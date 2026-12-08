# SAUROM

Plataforma de recopilación y análisis de big data para **defensa, salud, educación, agricultura y automatización**, escrita en Rust.

| Componente | Crate | Qué hace |
|---|---|---|
| Núcleo | `saurom-core` | Sectores, indicadores (traducidos es/en/zh) y base de datos SQLite |
| Recolector | `saurom-collector` | Descarga indicadores del Banco Mundial y la OMS y los guarda en SQLite |
| Web | `saurom-web` | Sitio multilingüe (español, inglés, mandarín), panel de datos y API JSON |

## Uso rápido

```bash
# 1. Recolectar datos (15 países por defecto, 2000-2025)
cargo run --release -p saurom-collector -- --db saurom.db

#    Opciones: --countries COL,USA,CHN  --sectors health,defense  --from 2010 --to 2025
#    Modo automático (cada 24 h): --every-hours 24

# 2. Levantar la web en http://localhost:8080
cargo run --release -p saurom-web -- --db saurom.db --addr 0.0.0.0:8080
```

Páginas: `/es`, `/en`, `/zh` y `/{idioma}/dashboard`.

### Recolección automática dentro de la web

```bash
SAUROM_COLLECT_EVERY_HOURS=24 SAUROM_BASE_URL=https://saurom.com cargo run --release -p saurom-web
```

## Publicar en Render

**Gratis (sin tarjeta):** en [render.com](https://render.com) → **New → Web Service** → elige este repositorio → *Language: Docker* → *Instance type: Free* → **Deploy**. No hace falta configurar variables.

- Usa el puerto `PORT` y la URL `RENDER_EXTERNAL_URL` que da Render automáticamente.
- Recolecta datos al arrancar y cada 24 h. En el plan gratis no hay disco: el servicio se duerme tras 15 min sin visitas y, al despertar, vuelve a recolectar (~30 s). Los mensajes de contacto no se conservan entre reinicios.

**De pago (Starter + disco):** ver comentarios en `render.yaml`; con dominio propio define `SAUROM_BASE_URL=https://tu-dominio`.

**Google Search Console:** crea una propiedad de tipo *Prefijo de URL*, elige verificación por *Etiqueta HTML*, copia solo el valor de `content="..."` y guárdalo en Render (Environment) como `SAUROM_GOOGLE_VERIFICATION`. Tras el redeploy pulsa *Verificar* y envía `https://TU-DOMINIO/sitemap.xml`. Con dominio propio, añádelo en **Settings → Custom Domains** y define `SAUROM_BASE_URL`.

**Formulario por correo:** crea una cuenta gratis en [Resend](https://resend.com) con el mismo correo de `SAUROM_CONTACT_EMAIL`, genera una API key y guárdala en Render (Environment) como `RESEND_API_KEY`. Cada mensaje del formulario llegará a ese correo (responder contesta directo al cliente).

## SEO

`/sitemap.xml` (los 3 idiomas con `hreflang`), `/robots.txt`, enlaces canónicos, Open Graph y datos estructurados `schema.org/Organization`.

## API

| Ruta | Descripción |
|---|---|
| `GET /api/sectors?lang=es` | Sectores e indicadores |
| `GET /api/countries` | Países con datos |
| `GET /api/observations?indicator=SH.DYN.MORT&countries=COL,USA` | Series de tiempo |
| `GET /api/stats` | Totales y última recolección |
| `POST /api/contact` | Formulario de contacto (JSON) |

## Añadir indicadores

Edita `crates/saurom-core/src/sectors.rs`: cada indicador tiene código, fuente y nombre en los tres idiomas.
Los textos del sitio están en `crates/saurom-web/locales/{es,en,zh}.json`.

## Tests

```bash
cargo test --workspace
```

Fuentes de datos: [Banco Mundial](https://data.worldbank.org) (CC BY 4.0) y [OMS – GHO](https://www.who.int/data/gho).
Plan técnico y de negocio: [docs/PLAN.md](docs/PLAN.md).
