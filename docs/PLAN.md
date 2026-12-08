# SAUROM — Plan técnico y de negocio

## 1. Propuesta de valor
SAUROM recopila, normaliza y analiza datos de múltiples fuentes para que gobiernos, empresas y ONG tomen decisiones en cinco sectores: **defensa, salud, educación, agricultura y automatización**. Ofrece paneles listos para usar, una API de datos y proyectos a medida, en **español, inglés y mandarín**.

## 2. Clientes objetivo
| Sector | Clientes | Ejemplos de producto |
|---|---|---|
| Defensa | Ministerios, centros de estudios estratégicos, contratistas | Comparativas de gasto militar, monitoreo de fuentes abiertas (OSINT) |
| Salud | Secretarías de salud, aseguradoras, hospitales | Indicadores epidemiológicos, planificación de capacidad |
| Educación | Ministerios, universidades, edtech | Cobertura, deserción, inversión por estudiante |
| Agricultura | Gremios, cooperativas, agroindustria, bancos agrarios | Rendimientos, clima, precios, uso del suelo |
| Automatización | Industria, manufactura, gobiernos digitales | I+D, adopción tecnológica, datos de sensores (IoT) |

## 3. Fuentes de datos
**Fase 1 (ya integradas, gratuitas):** Banco Mundial (API v2), OMS (GHO OData).
**Fase 2 (gratuitas, por integrar):** FAO (FAOSTAT), UNESCO UIS, SIPRI, OCDE, NASA POWER (clima), datos abiertos nacionales (p. ej. datos.gov.co, INEGI).
**Fase 3 (comerciales / privadas):** imágenes satelitales (Sentinel/Planet), sensores IoT de clientes, datos propios de clientes bajo contrato.

Principios: solo fuentes legales y con licencia compatible, sin datos personales salvo consentimiento y contrato; cumplimiento de la Ley 1581 de 2012 (Colombia), GDPR (UE) y PIPL (China) según el mercado.

## 4. Arquitectura
```
Fuentes (APIs, archivos, IoT)
        │
  saurom-collector (Rust, tokio + reqwest)  ── programado (--every-hours / cron)
        │
  Almacenamiento: SQLite (MVP) → PostgreSQL/TimescaleDB → data lake (S3 + Parquet)
        │
  saurom-web (Rust, axum): sitio es/en/zh, panel, API JSON
        │
  Clientes: navegador, integraciones vía API
```
Evolución técnica:
1. **MVP (actual):** binarios Rust + SQLite en un solo servidor.
2. **Crecimiento:** PostgreSQL, autenticación y claves de API, colas (NATS/Kafka) para ingesta en tiempo real, Docker + CI.
3. **Escala:** data lake en Parquet con Apache Arrow/DataFusion (Rust), modelos de predicción, despliegue en Kubernetes con réplicas en varias regiones.

## 5. Modelo de negocio
| Línea | Precio orientativo |
|---|---|
| Panel público (gratuito) | Atrae clientes y posiciona la marca |
| Suscripción Pro (panel + exportaciones) | US$ 49–199 / mes por usuario |
| API de datos | US$ 0,5–2 por 1.000 consultas o planes mensuales |
| Proyectos a medida (consultoría, integraciones, IoT) | US$ 5.000–50.000 por proyecto |
| Contratos institucionales (gobierno, defensa) | Licitaciones anuales |

## 6. Costos estimados (primer año)
| Concepto | Mensual (US$) |
|---|---|
| Servidor cloud (MVP, 2 vCPU / 4 GB) | 20–40 |
| Base de datos administrada (fase 2) | 50–150 |
| Dominio, correo, CDN | 10–20 |
| Almacenamiento y backups | 10–30 |
| **Total infraestructura MVP** | **≈ 40–90** |

Personal mínimo recomendado: 1 ingeniero de datos/backend (Rust), 1 analista de datos, 1 comercial con conocimiento sectorial. Constitución legal en Colombia como S.A.S. (registro en Cámara de Comercio, RUT, cuenta bancaria).

## 7. Hoja de ruta
| Mes | Hito |
|---|---|
| 1 | MVP online con dominio propio (saurom.com / saurom.co), 5 sectores, 3 idiomas |
| 2 | Fuentes fase 2 (FAO, UNESCO, SIPRI), exportación CSV, autenticación |
| 3 | API con claves y planes de pago, primeros clientes piloto |
| 4–6 | PostgreSQL/TimescaleDB, alertas automáticas, ingesta IoT para agricultura y automatización |
| 6–12 | Modelos predictivos, contratos institucionales, expansión a mercados de habla inglesa y china |

## 8. Riesgos
- **Regulación (defensa y salud):** trabajar solo con datos abiertos o autorizados; revisión legal antes de cada contrato.
- **Calidad de datos:** validación automática y trazabilidad de la fuente en cada registro.
- **Seguridad:** cifrado en tránsito (HTTPS), copias de seguridad, control de acceso por roles.
