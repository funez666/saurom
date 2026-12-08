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

1. En [render.com](https://render.com) → **New → Blueprint** → elige este repositorio (usa `render.yaml`).
2. Escribe `SAUROM_BASE_URL` con tu dominio (p. ej. `https://saurom.com`).
3. En **Settings → Custom Domains** añade tu dominio y crea los registros DNS que indica Render.
4. En [Google Search Console](https://search.google.com/search-console) verifica el dominio y envía `https://TU-DOMINIO/sitemap.xml`.

El servicio usa el plan *Starter* con un disco de 1 GB en `/data` para guardar la base de datos y recolecta datos al arrancar y cada 24 h.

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
