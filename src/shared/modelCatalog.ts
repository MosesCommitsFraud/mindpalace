// Model catalog for the chat model picker, taken from DevBench's bundled model manifest
// (apps/server/src/provider/model-manifest.json, updated 2026-11-30T21:30:00Z): the concrete models per provider,
// their reasoning levels (incl. Ultracode / Ultrathink), Fast Mode and context window options.
// Codex lists models live in DevBench (app-server model/list); here its manifest entries are used
// with Codex's usual levels and the Fast service tier.

export interface CatalogOption {
  id: string;
  label: string;
  description?: string;
  isDefault?: boolean;
  /** Not a CLI value: the keyword goes into the prompt (Ultrathink). */
  promptInjected?: boolean;
}

export interface CatalogModel {
  /** "local": built at runtime from the measured levels (lib/providers.ts localCatalogModel). */
  provider: "claude" | "codex" | "local";
  slug: string;
  name: string;
  status: "current" | "legacy";
  aliases: string[];
  efforts: CatalogOption[];
  /** Claude: settings.fastMode. Codex: service_tier "fast". */
  fastMode: boolean;
  contextWindows?: CatalogOption[];
  /** contextWindow id -> suffix appended to the model id (e.g. "[1m]"). */
  contextSuffix?: Record<string, string>;
  /** Models with an on/off thinking switch instead of levels (current value). */
  thinking?: boolean;
  /** Level -> value passed to --effort (null = none); Ultracode maps to xhigh plus settings.ultracode. */
  effortMap?: Record<string, string | null>;
}

export const MODEL_CATALOG: CatalogModel[] = [
  {
    "provider": "claude",
    "slug": "claude-opus-5-5",
    "name": "Claude Opus 5.5",
    "status": "current",
    "aliases": [
      "opus",
      "opus-5.5",
      "claude-opus-5.5"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultracode",
        "label": "Ultracode",
        "description": "Sehr hoher Denkaufwand plus Multi-Agent-Workflow"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": true,
    "effortMap": {
      "ultracode": "xhigh",
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-sonnet-5-5",
    "name": "Claude Sonnet 5.5",
    "status": "current",
    "aliases": [
      "sonnet",
      "sonnet-5.5",
      "claude-sonnet-5.5"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel"
      },
      {
        "id": "high",
        "label": "Hoch",
        "isDefault": true
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultracode",
        "label": "Ultracode",
        "description": "Sehr hoher Denkaufwand plus Multi-Agent-Workflow"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": false,
    "effortMap": {
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-fable-5-2",
    "name": "Claude Fable 5.2",
    "status": "current",
    "aliases": [
      "fable",
      "fable-5.2",
      "claude-fable-5.2"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultracode",
        "label": "Ultracode",
        "description": "Sehr hoher Denkaufwand plus Multi-Agent-Workflow"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": true,
    "effortMap": {
      "ultracode": "xhigh",
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-fable-5-1",
    "name": "Claude Fable 5.1",
    "status": "legacy",
    "aliases": [
      "fable-5.1",
      "claude-fable-5.1"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultracode",
        "label": "Ultracode",
        "description": "Sehr hoher Denkaufwand plus Multi-Agent-Workflow"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": false,
    "effortMap": {
      "ultracode": "xhigh",
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-fable-5",
    "name": "Claude Fable 5",
    "status": "legacy",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultracode",
        "label": "Ultracode",
        "description": "Sehr hoher Denkaufwand plus Multi-Agent-Workflow"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": false,
    "effortMap": {
      "ultracode": "xhigh",
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-opus-5",
    "name": "Claude Opus 5",
    "status": "legacy",
    "aliases": [
      "opus-5",
      "claude-opus-5.0",
      "claude-opus-5-0"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel"
      },
      {
        "id": "high",
        "label": "Hoch",
        "isDefault": true
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultracode",
        "label": "Ultracode",
        "description": "Sehr hoher Denkaufwand plus Multi-Agent-Workflow"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": true,
    "effortMap": {
      "ultracode": "xhigh",
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-opus-4-8",
    "name": "Claude Opus 4.8",
    "status": "legacy",
    "aliases": [
      "opus-4.8",
      "claude-opus-4.8"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel"
      },
      {
        "id": "high",
        "label": "Hoch",
        "isDefault": true
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultracode",
        "label": "Ultracode",
        "description": "Sehr hoher Denkaufwand plus Multi-Agent-Workflow"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": true,
    "effortMap": {
      "ultracode": "xhigh",
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-opus-4-7",
    "name": "Claude Opus 4.7",
    "status": "legacy",
    "aliases": [
      "opus-4.7",
      "claude-opus-4.7"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel"
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch",
        "isDefault": true
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": true,
    "effortMap": {
      "xhigh": "max",
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-opus-4-6",
    "name": "Claude Opus 4.6",
    "status": "legacy",
    "aliases": [
      "opus-4.6",
      "claude-opus-4.6",
      "claude-opus-4-6-20251117"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel"
      },
      {
        "id": "high",
        "label": "Hoch",
        "isDefault": true
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": true,
    "contextWindows": [
      {
        "id": "200k",
        "label": "200k"
      },
      {
        "id": "1m",
        "label": "1M",
        "isDefault": true
      }
    ],
    "contextSuffix": {
      "1m": "[1m]"
    },
    "effortMap": {
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-opus-4-5",
    "name": "Claude Opus 4.5",
    "status": "legacy",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel"
      },
      {
        "id": "high",
        "label": "Hoch",
        "isDefault": true
      },
      {
        "id": "max",
        "label": "Maximal"
      }
    ],
    "fastMode": true
  },
  {
    "provider": "claude",
    "slug": "claude-sonnet-5",
    "name": "Claude Sonnet 5",
    "status": "legacy",
    "aliases": [
      "sonnet-5",
      "claude-sonnet-5.0",
      "claude-sonnet-5-0"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel"
      },
      {
        "id": "high",
        "label": "Hoch",
        "isDefault": true
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": false,
    "effortMap": {
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-sonnet-4-6",
    "name": "Claude Sonnet 4.6",
    "status": "legacy",
    "aliases": [
      "sonnet-4.6",
      "claude-sonnet-4.6",
      "claude-sonnet-4-6-20251117"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel"
      },
      {
        "id": "high",
        "label": "Hoch",
        "isDefault": true
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": false,
    "contextWindows": [
      {
        "id": "200k",
        "label": "200k",
        "isDefault": true
      },
      {
        "id": "1m",
        "label": "1M"
      }
    ],
    "contextSuffix": {
      "1m": "[1m]"
    },
    "effortMap": {
      "max": "high",
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-haiku-5-5",
    "name": "Claude Haiku 5.5",
    "status": "current",
    "aliases": [
      "haiku",
      "haiku-5.5",
      "claude-haiku-5.5"
    ],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      },
      {
        "id": "max",
        "label": "Maximal"
      },
      {
        "id": "ultracode",
        "label": "Ultracode",
        "description": "Sehr hoher Denkaufwand plus Multi-Agent-Workflow"
      },
      {
        "id": "ultrathink",
        "label": "Ultrathink",
        "description": "Schlüsselwort „ultrathink“ im Prompt",
        "promptInjected": true
      }
    ],
    "fastMode": false,
    "effortMap": {
      "ultrathink": null
    }
  },
  {
    "provider": "claude",
    "slug": "claude-haiku-4-5",
    "name": "Claude Haiku 4.5",
    "status": "legacy",
    "aliases": [
      "haiku-4.5",
      "claude-haiku-4.5",
      "claude-haiku-4-5-20251001"
    ],
    "efforts": [],
    "fastMode": false,
    "thinking": true
  },
  {
    "provider": "codex",
    "slug": "gpt-6.1-sol",
    "name": "GPT-6.1 Sol",
    "status": "current",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      }
    ],
    "fastMode": true
  },
  {
    "provider": "codex",
    "slug": "gpt-6-astra",
    "name": "GPT-6 Astra",
    "status": "current",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      }
    ],
    "fastMode": true
  },
  {
    "provider": "codex",
    "slug": "gpt-6-luna",
    "name": "GPT-6 Luna",
    "status": "current",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      }
    ],
    "fastMode": true
  },
  {
    "provider": "codex",
    "slug": "gpt-6-sol",
    "name": "GPT-6 Sol",
    "status": "legacy",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      }
    ],
    "fastMode": true
  },
  {
    "provider": "codex",
    "slug": "gpt-5.6-sol",
    "name": "GPT-5.6 Sol",
    "status": "legacy",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      }
    ],
    "fastMode": true
  },
  {
    "provider": "codex",
    "slug": "gpt-5.6-terra",
    "name": "GPT-5.6 Terra",
    "status": "legacy",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      }
    ],
    "fastMode": true
  },
  {
    "provider": "codex",
    "slug": "gpt-5.6-luna",
    "name": "GPT-5.6 Luna",
    "status": "legacy",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      }
    ],
    "fastMode": true
  },
  {
    "provider": "codex",
    "slug": "gpt-5.5",
    "name": "GPT-5.5",
    "status": "legacy",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      }
    ],
    "fastMode": true
  },
  {
    "provider": "codex",
    "slug": "gpt-5.4-mini",
    "name": "GPT-5.4 Mini",
    "status": "legacy",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      }
    ],
    "fastMode": true
  },
  {
    "provider": "codex",
    "slug": "gpt-5.3-codex-spark",
    "name": "GPT-5.3 Codex Spark",
    "status": "legacy",
    "aliases": [],
    "efforts": [
      {
        "id": "low",
        "label": "Niedrig"
      },
      {
        "id": "medium",
        "label": "Mittel",
        "isDefault": true
      },
      {
        "id": "high",
        "label": "Hoch"
      },
      {
        "id": "xhigh",
        "label": "Sehr hoch"
      }
    ],
    "fastMode": true
  }
];

export function catalogModels(provider: "claude" | "codex"): CatalogModel[] {
  return MODEL_CATALOG.filter((m) => m.provider === provider);
}

/** Finds a model by slug or alias ("opus", "sonnet", "haiku" resolve to the current ones). */
export function findCatalogModel(provider: string, idOrAlias: string | null | undefined): CatalogModel | undefined {
  if (!idOrAlias) return undefined;
  const v = idOrAlias.replace(/\[1m\]$/, "").toLowerCase();
  return MODEL_CATALOG.find((m) => m.provider === provider && (m.slug === v || m.aliases.includes(v)));
}
