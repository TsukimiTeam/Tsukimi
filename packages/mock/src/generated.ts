// Generated from schemas/openapi.json; SHA-256 71b080f691b79568c0a58f0c68769e7b63010c7b1fd832484068d0fa7983a261
export const operations = [
  {
    "method": "GET",
    "path": "/api/v1/health",
    "body": null,
    "response": "Health",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/capabilities",
    "body": null,
    "response": "Capabilities",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/auth/setup",
    "body": "SetupRequest",
    "response": "Session",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/auth/login",
    "body": "LoginRequest",
    "response": "Session",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/auth/session",
    "body": null,
    "response": "Session",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/remote/host",
    "body": null,
    "response": "RemoteHost",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/remote/snapshot",
    "body": null,
    "response": "RemoteSnapshot",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/remote/instances",
    "body": null,
    "response": "RemoteSnapshot",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/remote/events",
    "body": null,
    "response": "RemoteEventPage",
    "idempotent": false,
    "pathParameters": {},
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "POST",
    "path": "/api/v1/remote/instances/{id}/files/list",
    "body": "RemoteDirectoryInput",
    "response": "RemoteDirectory",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/remote/accounts",
    "body": null,
    "response": "RemoteAccountList",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/remote/accounts/{username}",
    "body": "RemoteAccountCreate",
    "response": "RemoteAccount",
    "idempotent": true,
    "pathParameters": {
      "username": {
        "$ref": "#/components/schemas/RemoteUsername"
      }
    },
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/remote/accounts/{username}",
    "body": "RemoteAccountUpdate",
    "response": "RemoteAccount",
    "idempotent": true,
    "pathParameters": {
      "username": {
        "$ref": "#/components/schemas/RemoteUsername"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/remote/audit",
    "body": null,
    "response": "RemoteAuditPage",
    "idempotent": false,
    "pathParameters": {},
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "GET",
    "path": "/api/v1/settings",
    "body": null,
    "response": "Settings",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/settings",
    "body": "SettingsPatch",
    "response": "Settings",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances",
    "body": null,
    "response": "InstancePage",
    "idempotent": false,
    "pathParameters": {},
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "POST",
    "path": "/api/v1/instances",
    "body": "InstanceInput",
    "response": "Instance",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}",
    "body": null,
    "response": "Instance",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/tasks",
    "body": null,
    "response": "TaskPage",
    "idempotent": false,
    "pathParameters": {},
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "GET",
    "path": "/api/v1/tasks/{id}",
    "body": null,
    "response": "Task",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/tasks/probe",
    "body": "ProbeInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/tasks/{id}/cancel",
    "body": "Empty",
    "response": "Task",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/tasks/{id}/retry",
    "body": "Empty",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/events",
    "body": null,
    "response": "EventPage",
    "idempotent": false,
    "pathParameters": {},
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "GET",
    "path": "/api/v1/snapshot",
    "body": null,
    "response": "Snapshot",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/auth/logout",
    "body": "Empty",
    "response": "Ok",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/runtimes/catalog",
    "body": null,
    "response": "RuntimeCatalog",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/runtimes/platform",
    "body": null,
    "response": "PlatformReport",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/runtimes",
    "body": null,
    "response": "RuntimePage",
    "idempotent": false,
    "pathParameters": {},
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "GET",
    "path": "/api/v1/runtimes/{id}",
    "body": null,
    "response": "Runtime",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/runtimes/plan",
    "body": "RuntimePlanInput",
    "response": "RuntimePlan",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/runtimes/install",
    "body": "RuntimeInstallInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/runtimes/import",
    "body": "RuntimeImportInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/runtimes/register",
    "body": "RuntimeRegisterInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/runtimes/{id}/health",
    "body": "RuntimeActionInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/runtimes/{id}/repair",
    "body": "RuntimeActionInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/runtimes/{id}/uninstall",
    "body": "RuntimeActionInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/runtimes/{id}/export",
    "body": "RuntimeActionInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/runtime-bindings",
    "body": null,
    "response": "RuntimeBindings",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/runtime-bindings",
    "body": "RuntimeBindingsInput",
    "response": "RuntimeBindings",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/bindings",
    "body": null,
    "response": "RuntimeBindings",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/instances/{id}/bindings",
    "body": "RuntimeBindingsInput",
    "response": "RuntimeBindings",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/network/settings",
    "body": null,
    "response": "NetworkConfiguration",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/network/settings",
    "body": "NetworkConfiguration",
    "response": "NetworkConfiguration",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/owner/state",
    "body": null,
    "response": "OwnerState",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/owner/shutdown",
    "body": "OwnerShutdownInput",
    "response": "OwnerStopping",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/inspect",
    "body": "InspectInstanceInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/import",
    "body": "ImportInstanceInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/plan",
    "body": "InstancePlanInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/install",
    "body": "ApplyPlanInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/start",
    "body": "InstanceActionInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/stop",
    "body": "InstanceActionInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/restart",
    "body": "InstanceActionInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/forget",
    "body": "InstanceActionInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/configuration",
    "body": null,
    "response": "InstanceConfiguration",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/instances/{id}/configuration",
    "body": "ConfigurationInput",
    "response": "InstanceConfiguration",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/bridge",
    "body": null,
    "response": "InstanceBridge",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/instances/{id}/bridge",
    "body": "BridgeConfigureInput",
    "response": "BridgeConfiguration",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/bridge/history",
    "body": null,
    "response": "BridgeHistoryPage",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "GET",
    "path": "/api/v1/plugins/catalog",
    "body": null,
    "response": "PluginCatalog",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/plugins/market",
    "body": null,
    "response": "MarketPage",
    "idempotent": false,
    "pathParameters": {},
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 50
      },
      "search": {
        "type": "string",
        "maxLength": 128
      },
      "category": {
        "type": "string"
      },
      "source": {
        "type": "string"
      },
      "type": {
        "enum": [
          "git",
          "javascript"
        ]
      },
      "verified": {
        "enum": [
          "true",
          "false"
        ]
      },
      "installed": {
        "enum": [
          "true",
          "false"
        ]
      },
      "favorite": {
        "enum": [
          "true",
          "false"
        ]
      },
      "trustMode": {
        "enum": [
          "repository",
          "branch",
          "commit",
          "file_hash"
        ]
      },
      "framework": {
        "enum": [
          "miao",
          "trss",
          "unknown"
        ]
      }
    }
  },
  {
    "method": "GET",
    "path": "/api/v1/plugins/market/items/{id}",
    "body": null,
    "response": "MarketItem",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "$ref": "#/components/schemas/Sha256"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/plugins/market/protection",
    "body": null,
    "response": "PluginProtectionStatus",
    "idempotent": false,
    "pathParameters": {},
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "PUT",
    "path": "/api/v1/plugins/market/protection",
    "body": "PluginProtectionSettings",
    "response": "PluginProtectionSettings",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/plugins/market/protection/action",
    "body": "PluginProtectionAction",
    "response": "PluginProtectionReceipt",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/plugins/market/sources",
    "body": null,
    "response": "MarketSources",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/plugins/market/sources",
    "body": "MarketSourceInput",
    "response": "MarketId",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/plugins/market/sync",
    "body": "MarketSourceAction",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/plugins/market/resolve",
    "body": "MarketTargetInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/market-plugins/plan",
    "body": "MarketChangeInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/market-plugins/apply",
    "body": "ProjectPlanApply",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/plugins/market/remove-source",
    "body": "MarketSourceAction",
    "response": "MarketId",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/plugins/market/clear-cache",
    "body": "MarketSourceAction",
    "response": "MarketId",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/plugins/market/personal",
    "body": "MarketPersonalInput",
    "response": "MarketId",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/plugins/market/preferences",
    "body": "MarketPreference",
    "response": "MarketId",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/plugins/scan",
    "body": "PluginScanInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/plugins/plan",
    "body": "PluginChangeInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/plugins/apply",
    "body": "ProjectPlanApply",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/dependencies/plan",
    "body": "DependencyPlanInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/dependencies/apply",
    "body": "ProjectPlanApply",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/config/guoba/grants",
    "body": null,
    "response": "GuobaGrants",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/instances/{id}/config/guoba/grants",
    "body": "GuobaGrantInput",
    "response": "GuobaGrantReceipt",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/config/guoba/schema",
    "body": "GuobaSelection",
    "response": "GuobaForm",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/config/guoba/read",
    "body": "GuobaSelection",
    "response": "GuobaConfig",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/config/guoba/validate",
    "body": "GuobaValidationInput",
    "response": "GuobaValidation",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/config/guoba/resolve",
    "body": "GuobaResolveInput",
    "response": "GuobaResolution",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/config/guoba/save",
    "body": "GuobaSaveInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/diagnostics",
    "body": null,
    "response": "InstanceDiagnostics",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/diagnostics/export",
    "body": null,
    "response": "DiagnosticReport",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/diagnostics/repair",
    "body": "DiagnosticRepairInput",
    "response": "DiagnosticRepairReceipt",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/database/leveldb/inspect",
    "body": "LevelDbInspectInput",
    "response": "LevelDbInspection",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/database/redis/status",
    "body": null,
    "response": "InstanceRedisStatus",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/database/redis/scan",
    "body": "RedisScanInput",
    "response": "RedisKeyPage",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/database/redis/read",
    "body": "RedisReadInput",
    "response": "RedisValuePage",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/database/redis/write-preview",
    "body": "RedisWriteChange",
    "response": "RedisWritePreview",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/database/redis/write",
    "body": "RedisWriteInput",
    "response": "RedisWriteReceipt",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/resource-history",
    "body": null,
    "response": "ResourceHistoryPage",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      },
      "resolution": {
        "enum": [
          "raw",
          "hourly"
        ],
        "default": "raw"
      }
    }
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/run-history",
    "body": null,
    "response": "RunHistoryPage",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/schedules",
    "body": null,
    "response": "SchedulePage",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/schedules",
    "body": "ScheduleInput",
    "response": "InstanceSchedule",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/instances/{id}/schedules/{scheduleId}",
    "body": "ScheduleInput",
    "response": "InstanceSchedule",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "scheduleId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/schedules/{scheduleId}/runs",
    "body": null,
    "response": "ScheduleRunPage",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "scheduleId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100,
        "default": 50
      }
    }
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/database/sqlite/scan",
    "body": "SqliteSensitiveApproval",
    "response": "SqliteDatabaseScan",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/database/sqlite/schema",
    "body": "SqliteTarget",
    "response": "SqliteSchema",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/database/sqlite/query",
    "body": "SqliteQueryInput",
    "response": "SqliteDataPage",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/database/sqlite/export",
    "body": "SqliteExportInput",
    "response": "SqliteExportPage",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/backups/sqlite/list",
    "body": "SqliteSensitiveApproval",
    "response": "SqliteBackupList",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/backups/sqlite/create",
    "body": "SqliteBackupInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/backups/sqlite/preview",
    "body": "SqliteRestoreTarget",
    "response": "SqliteRestorePreview",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/backups/sqlite/restore",
    "body": "SqliteRestoreInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/backups/instance/list",
    "body": "SqliteSensitiveApproval",
    "response": "InstanceSnapshotList",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/backups/instance/create",
    "body": "InstanceSnapshotInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/backups/instance/restore",
    "body": "InstanceSnapshotRestoreInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/migrations/target",
    "body": null,
    "response": "MigrationTarget",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/migration/export",
    "body": "MigrationExportInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/migration/ticket",
    "body": "SqliteSensitiveApproval",
    "response": "MigrationTicket",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/migrations/import",
    "body": "MigrationImportInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/migration/activate",
    "body": "MigrationActivateInput",
    "response": "MigrationActivated",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/config/profile",
    "body": null,
    "response": "FrameworkConfigProfile",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/config/files/read",
    "body": "ConfigDocumentTarget",
    "response": "ConfigDocument",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/config/files/preview",
    "body": "ConfigDocumentEdit",
    "response": "ConfigDocumentPreview",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/config/files/write",
    "body": "ConfigDocumentWrite",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/config/files/history",
    "body": "ConfigDocumentTarget",
    "response": "ConfigDocumentHistory",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/config/files/restore",
    "body": "ConfigDocumentRestore",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/process",
    "body": null,
    "response": "InstanceProcess",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/metrics",
    "body": null,
    "response": "InstanceMetrics",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/logs",
    "body": null,
    "response": "InstanceLogPage",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {
      "after": {
        "type": "integer",
        "minimum": 0
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 64,
        "default": 50
      }
    }
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/terminal/input",
    "body": "TerminalInput",
    "response": "TerminalInputReceipt",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/terminal/resize",
    "body": "ResizeInput",
    "response": "TerminalSession",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/files/list",
    "body": "FileListInput",
    "response": "FileList",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/files/read",
    "body": "FileReadInput",
    "response": "FileReadResult",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/instances/{id}/files/write",
    "body": "FileWriteInput",
    "response": "FileDigest",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "POST",
    "path": "/api/v1/network/probe",
    "body": "NetworkProbeInput",
    "response": "TaskAccepted",
    "idempotent": true,
    "pathParameters": {},
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/instances/{id}/isolation",
    "body": null,
    "response": "InstanceIsolation",
    "idempotent": false,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "PUT",
    "path": "/api/v1/instances/{id}/isolation",
    "body": "IsolationInput",
    "response": "InstanceIsolation",
    "idempotent": true,
    "pathParameters": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    },
    "queries": {}
  },
  {
    "method": "GET",
    "path": "/api/v1/isolation/capabilities",
    "body": null,
    "response": "IsolationCapabilities",
    "idempotent": false,
    "pathParameters": {},
    "queries": {}
  }
] as const;

export const definitions = {
  "JsonValue": {
    "anyOf": [
      {
        "type": "null"
      },
      {
        "type": "boolean"
      },
      {
        "type": "number"
      },
      {
        "type": "string"
      },
      {
        "type": "array",
        "items": {
          "$ref": "#/$defs/JsonValue"
        }
      },
      {
        "type": "object",
        "additionalProperties": {
          "$ref": "#/$defs/JsonValue"
        }
      }
    ]
  },
  "Health": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "status",
      "protocolVersion",
      "version"
    ],
    "properties": {
      "status": {
        "const": "ok"
      },
      "protocolVersion": {
        "const": 1
      },
      "version": {
        "type": "string",
        "minLength": 1
      }
    }
  },
  "BridgeConfigureInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "revision",
      "action",
      "confirmed"
    ],
    "properties": {
      "revision": {
        "type": "integer",
        "minimum": 0
      },
      "action": {
        "enum": [
          "install",
          "enable",
          "disable",
          "revoke",
          "uninstall",
          "rollback",
          "monitoring"
        ]
      },
      "confirmed": {
        "const": true
      },
      "advancedMonitoring": {
        "type": "boolean"
      }
    },
    "allOf": [
      {
        "if": {
          "properties": {
            "action": {
              "const": "monitoring"
            }
          },
          "required": [
            "action"
          ]
        },
        "then": {
          "properties": {
            "advancedMonitoring": {
              "type": "boolean"
            }
          },
          "required": [
            "advancedMonitoring"
          ]
        }
      },
      {
        "if": {
          "properties": {
            "action": {
              "enum": [
                "enable",
                "disable",
                "revoke",
                "uninstall",
                "rollback"
              ]
            }
          },
          "required": [
            "action"
          ]
        },
        "then": {
          "not": {
            "properties": {
              "advancedMonitoring": {
                "type": "boolean"
              }
            },
            "required": [
              "advancedMonitoring"
            ]
          }
        }
      }
    ]
  },
  "BridgeConfiguration": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "revision",
      "artifactSha256",
      "version",
      "previousSha256",
      "enabled",
      "advancedMonitoring"
    ],
    "properties": {
      "revision": {
        "type": "integer",
        "minimum": 0
      },
      "artifactSha256": {
        "type": [
          "string",
          "null"
        ],
        "pattern": "^[a-f0-9]{64}$"
      },
      "version": {
        "type": [
          "string",
          "null"
        ]
      },
      "previousSha256": {
        "type": [
          "string",
          "null"
        ],
        "pattern": "^[a-f0-9]{64}$"
      },
      "enabled": {
        "type": "boolean"
      },
      "advancedMonitoring": {
        "type": "boolean"
      }
    }
  },
  "Sha256": {
    "type": "string",
    "pattern": "^[a-f0-9]{64}$"
  },
  "GitObjectId": {
    "type": "string",
    "pattern": "^[a-f0-9]{40}$"
  },
  "PluginId": {
    "type": "string",
    "minLength": 1,
    "maxLength": 64,
    "pattern": "^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9_-])?$"
  },
  "PluginAction": {
    "enum": [
      "install",
      "update",
      "disable",
      "enable",
      "uninstall",
      "rollback"
    ]
  },
  "PluginDiskState": {
    "enum": [
      "enabled",
      "disabled",
      "retained",
      "uninstalled"
    ]
  },
  "PluginCatalogVersion": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "commit",
      "tree",
      "version",
      "dependencies",
      "lifecycleScripts",
      "licenseBlob"
    ],
    "properties": {
      "commit": {
        "$ref": "#/$defs/GitObjectId"
      },
      "tree": {
        "$ref": "#/$defs/GitObjectId"
      },
      "version": {
        "type": [
          "string",
          "null"
        ]
      },
      "dependencies": {
        "type": "object",
        "additionalProperties": {
          "type": "string"
        }
      },
      "lifecycleScripts": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "licenseBlob": {
        "anyOf": [
          {
            "$ref": "#/$defs/GitObjectId"
          },
          {
            "type": "null"
          }
        ]
      }
    }
  },
  "PluginCatalogItem": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "name",
      "directory",
      "repository",
      "frameworks",
      "license",
      "versions",
      "category",
      "checkoutAvailable",
      "reason",
      "reviewedOn",
      "redistributionAllowed"
    ],
    "properties": {
      "id": {
        "$ref": "#/$defs/PluginId"
      },
      "name": {
        "type": "string"
      },
      "directory": {
        "type": "string"
      },
      "repository": {
        "type": "string",
        "pattern": "^https://"
      },
      "frameworks": {
        "type": "array",
        "items": {
          "enum": [
            "trss",
            "miao"
          ]
        }
      },
      "license": {
        "type": [
          "string",
          "null"
        ]
      },
      "versions": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/PluginCatalogVersion"
        }
      },
      "category": {
        "type": "string"
      },
      "checkoutAvailable": {
        "type": "boolean"
      },
      "reason": {
        "type": [
          "string",
          "null"
        ]
      },
      "reviewedOn": {
        "type": "string"
      },
      "redistributionAllowed": {
        "const": false
      }
    }
  },
  "PluginCatalog": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "source",
      "items",
      "customSourcesSupported",
      "thirdPartyIndexesSupported"
    ],
    "properties": {
      "source": {
        "const": "bundled_reviewed"
      },
      "items": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/PluginCatalogItem"
        }
      },
      "customSourcesSupported": {
        "const": false
      },
      "thirdPartyIndexesSupported": {
        "const": false
      }
    }
  },
  "PluginProtectionFinding": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "advisoryId",
      "registryId",
      "pluginName",
      "instanceId",
      "instanceName",
      "path",
      "version",
      "state",
      "reason",
      "evidence",
      "acknowledged",
      "withdrawn",
      "updatedAt"
    ],
    "properties": {
      "id": {
        "$ref": "#/$defs/Sha256"
      },
      "advisoryId": {
        "type": "string"
      },
      "registryId": {
        "type": "string"
      },
      "pluginName": {
        "type": "string"
      },
      "instanceId": {
        "type": [
          "string",
          "null"
        ]
      },
      "instanceName": {
        "type": [
          "string",
          "null"
        ]
      },
      "path": {
        "type": "string"
      },
      "version": {
        "type": "string"
      },
      "state": {
        "enum": [
          "blocked",
          "detected",
          "identity_required",
          "waiting_for_stop",
          "manual_review",
          "moving",
          "quarantined",
          "restoring",
          "restored"
        ]
      },
      "reason": {
        "type": "string"
      },
      "evidence": {
        "type": "string"
      },
      "acknowledged": {
        "type": "boolean"
      },
      "withdrawn": {
        "type": "boolean"
      },
      "updatedAt": {
        "type": "integer",
        "minimum": 0
      }
    }
  },
  "PluginProtectionSettings": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "automatic"
    ],
    "properties": {
      "automatic": {
        "type": "boolean"
      }
    }
  },
  "PluginProtectionStatus": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "automatic",
      "registryConfigured",
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "automatic": {
        "type": "boolean"
      },
      "registryConfigured": {
        "type": "boolean"
      },
      "items": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/PluginProtectionFinding"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      }
    }
  },
  "PluginProtectionAction": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "action",
      "confirmed"
    ],
    "properties": {
      "id": {
        "$ref": "#/$defs/Sha256"
      },
      "action": {
        "enum": [
          "acknowledge",
          "quarantine",
          "stop_and_quarantine",
          "restore"
        ]
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "PluginProtectionReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "taskId"
    ],
    "properties": {
      "id": {
        "$ref": "#/$defs/Sha256"
      },
      "taskId": {
        "type": [
          "string",
          "null"
        ]
      }
    }
  },
  "MarketId": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id"
    ],
    "properties": {
      "id": {
        "type": "string"
      }
    }
  },
  "MarketLink": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "text",
      "url"
    ],
    "properties": {
      "text": {
        "type": "string"
      },
      "url": {
        "type": "string"
      }
    }
  },
  "MarketCoordinate": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "repository",
      "reference",
      "path"
    ],
    "properties": {
      "repository": {
        "type": "string"
      },
      "reference": {
        "type": [
          "string",
          "null"
        ]
      },
      "path": {
        "type": [
          "string",
          "null"
        ]
      }
    }
  },
  "MarketOrigin": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "source",
      "file",
      "revision"
    ],
    "properties": {
      "source": {
        "type": "string"
      },
      "file": {
        "type": "string"
      },
      "revision": {
        "type": [
          "string",
          "null"
        ]
      }
    }
  },
  "MarketTrust": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "state",
      "mode",
      "recordId",
      "records",
      "revocations"
    ],
    "properties": {
      "state": {
        "enum": [
          "unverified",
          "verified",
          "outdated",
          "revoked",
          "unknown",
          "expired"
        ]
      },
      "mode": {
        "enum": [
          "repository",
          "branch",
          "commit",
          "file_hash",
          null
        ]
      },
      "recordId": {
        "type": [
          "string",
          "null"
        ]
      },
      "records": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/JsonValue"
        }
      },
      "revocations": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/JsonValue"
        }
      }
    }
  },
  "MarketItem": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "name",
      "description",
      "authors",
      "homepage",
      "targets",
      "coordinate",
      "type",
      "categories",
      "origins",
      "discontinued",
      "fieldSource",
      "fieldSources",
      "metadata",
      "catalogId",
      "favorite",
      "personalTrust",
      "note",
      "trust",
      "installable",
      "installReason",
      "conflicts",
      "installations"
    ],
    "properties": {
      "id": {
        "$ref": "#/$defs/Sha256"
      },
      "name": {
        "type": "string"
      },
      "description": {
        "type": "string"
      },
      "authors": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/MarketLink"
        }
      },
      "homepage": {
        "type": [
          "string",
          "null"
        ]
      },
      "targets": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/MarketLink"
        }
      },
      "coordinate": {
        "anyOf": [
          {
            "$ref": "#/$defs/MarketCoordinate"
          },
          {
            "type": "null"
          }
        ]
      },
      "type": {
        "enum": [
          "git",
          "javascript"
        ]
      },
      "categories": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "origins": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/MarketOrigin"
        }
      },
      "discontinued": {
        "type": "boolean"
      },
      "fieldSource": {
        "type": "string"
      },
      "fieldSources": {
        "$ref": "#/$defs/JsonValue"
      },
      "metadata": {
        "$ref": "#/$defs/MarketMetadata"
      },
      "catalogId": {
        "type": [
          "string",
          "null"
        ]
      },
      "installable": {
        "type": "boolean"
      },
      "installReason": {
        "type": [
          "string",
          "null"
        ]
      },
      "conflicts": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/JsonValue"
        }
      },
      "installations": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/MarketInstallation"
        }
      },
      "favorite": {
        "type": "boolean"
      },
      "personalTrust": {
        "type": "boolean"
      },
      "note": {
        "type": [
          "string",
          "null"
        ]
      },
      "trust": {
        "$ref": "#/$defs/MarketTrust"
      },
      "pluginSources": {
        "type": "array",
        "maxItems": 16,
        "items": {
          "$ref": "#/$defs/PluginSource"
        }
      }
    }
  },
  "PluginSource": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "url",
      "coordinate",
      "mirrors",
      "repositoryId",
      "ownerId",
      "trust",
      "target"
    ],
    "properties": {
      "id": {
        "type": "string"
      },
      "url": {
        "type": "string"
      },
      "coordinate": {
        "$ref": "#/$defs/MarketCoordinate"
      },
      "mirrors": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "repositoryId": {
        "type": [
          "string",
          "null"
        ]
      },
      "ownerId": {
        "type": [
          "string",
          "null"
        ]
      },
      "trust": {
        "$ref": "#/$defs/MarketTrust"
      },
      "target": {
        "anyOf": [
          {
            "$ref": "#/$defs/MarketTarget"
          },
          {
            "type": "null"
          }
        ]
      },
      "installable": {
        "type": "boolean"
      },
      "risk": {
        "$ref": "#/$defs/PluginSourceRisk"
      }
    }
  },
  "PluginSourceRisk": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "state",
      "advisories"
    ],
    "description": "Risk for the cached immutable target, evaluated against accepted signed advisories. no_match describes this check only. Installation rechecks the actual target.",
    "properties": {
      "state": {
        "enum": [
          "not_configured",
          "unresolved",
          "no_match",
          "blocked",
          "identity_required"
        ]
      },
      "advisories": {
        "type": "array",
        "items": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "id",
            "registryId",
            "reason",
            "evidence"
          ],
          "properties": {
            "id": {
              "type": "string"
            },
            "registryId": {
              "type": "string"
            },
            "reason": {
              "type": "string"
            },
            "evidence": {
              "type": "string"
            }
          }
        }
      }
    }
  },
  "MarketTarget": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "coordinate",
      "commit",
      "branch",
      "sha256",
      "versions",
      "preview",
      "previewTruncated",
      "trust",
      "resolvedAt",
      "warnings",
      "repositoryId",
      "ownerId"
    ],
    "properties": {
      "id": {
        "$ref": "#/$defs/Sha256"
      },
      "coordinate": {
        "$ref": "#/$defs/MarketCoordinate"
      },
      "commit": {
        "type": [
          "string",
          "null"
        ]
      },
      "branch": {
        "type": [
          "string",
          "null"
        ]
      },
      "sha256": {
        "type": [
          "string",
          "null"
        ]
      },
      "versions": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/MarketVersion"
        }
      },
      "preview": {
        "type": [
          "string",
          "null"
        ]
      },
      "previewTruncated": {
        "type": "boolean"
      },
      "trust": {
        "$ref": "#/$defs/MarketTrust"
      },
      "resolvedAt": {
        "type": "integer"
      },
      "warnings": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "repositoryId": {
        "type": [
          "string",
          "null"
        ]
      },
      "ownerId": {
        "type": [
          "string",
          "null"
        ]
      },
      "sourceId": {
        "type": [
          "string",
          "null"
        ],
        "pattern": "^[a-z0-9_][a-z0-9_-]{0,95}$"
      }
    }
  },
  "MarketVersion": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "kind",
      "name",
      "commit"
    ],
    "properties": {
      "kind": {
        "enum": [
          "branch",
          "tag"
        ]
      },
      "name": {
        "type": "string"
      },
      "commit": {
        "$ref": "#/$defs/GitObjectId"
      }
    }
  },
  "MarketInstallation": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "instanceId",
      "receipt",
      "recordedAt"
    ],
    "properties": {
      "instanceId": {
        "$ref": "#/$defs/ManagedId"
      },
      "receipt": {
        "$ref": "#/$defs/JsonValue"
      },
      "recordedAt": {
        "type": "integer"
      }
    }
  },
  "ManagedId": {
    "type": "string",
    "pattern": "^[a-f0-9]{32}$",
    "description": "Opaque lowercase hexadecimal identifier; the operation specifies whether this is a plan, runtime or process session."
  },
  "MarketMetadata": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "environment",
      "installNotes",
      "risks",
      "mirrors",
      "compatibilityNotes",
      "icon",
      "defaultBranch",
      "tag",
      "commit",
      "sha256",
      "dependencies"
    ],
    "properties": {
      "environment": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/MarketCompatibility"
        }
      },
      "installNotes": {
        "type": "string"
      },
      "risks": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "mirrors": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "compatibilityNotes": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "icon": {
        "type": [
          "string",
          "null"
        ]
      },
      "defaultBranch": {
        "type": [
          "string",
          "null"
        ]
      },
      "tag": {
        "type": [
          "string",
          "null"
        ]
      },
      "commit": {
        "type": [
          "string",
          "null"
        ]
      },
      "sha256": {
        "type": [
          "string",
          "null"
        ]
      },
      "dependencies": {
        "anyOf": [
          {
            "type": "object",
            "additionalProperties": {
              "type": "string"
            }
          },
          {
            "type": "null"
          }
        ]
      }
    }
  },
  "MarketCompatibility": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "framework",
      "version",
      "node",
      "os",
      "arch",
      "source",
      "tested"
    ],
    "properties": {
      "framework": {
        "type": "string"
      },
      "version": {
        "type": [
          "string",
          "null"
        ]
      },
      "node": {
        "type": [
          "string",
          "null"
        ]
      },
      "os": {
        "type": [
          "string",
          "null"
        ]
      },
      "arch": {
        "type": [
          "string",
          "null"
        ]
      },
      "source": {
        "type": "string"
      },
      "tested": {
        "type": "boolean"
      }
    }
  },
  "MarketTargetInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "versionKind",
      "confirmed"
    ],
    "properties": {
      "id": {
        "$ref": "#/$defs/Sha256"
      },
      "versionKind": {
        "enum": [
          "latest",
          "branch",
          "tag",
          "commit"
        ]
      },
      "version": {
        "type": [
          "string",
          "null"
        ],
        "maxLength": 200
      },
      "confirmed": {
        "const": true
      },
      "sourceId": {
        "type": [
          "string",
          "null"
        ],
        "pattern": "^[a-z0-9_][a-z0-9_-]{0,95}$"
      }
    },
    "allOf": [
      {
        "if": {
          "properties": {
            "versionKind": {
              "const": "latest"
            }
          }
        },
        "then": {
          "properties": {
            "version": {
              "type": "null"
            }
          }
        },
        "else": {
          "required": [
            "version"
          ],
          "properties": {
            "version": {
              "type": "string",
              "minLength": 1
            }
          }
        }
      },
      {
        "if": {
          "properties": {
            "versionKind": {
              "const": "commit"
            }
          }
        },
        "then": {
          "properties": {
            "version": {
              "$ref": "#/$defs/GitObjectId"
            }
          }
        }
      }
    ]
  },
  "MarketChangeInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "marketId",
      "action",
      "installDependencies",
      "trustedOnly",
      "confirmed",
      "confirmedUnknownCompatibility"
    ],
    "properties": {
      "marketId": {
        "$ref": "#/$defs/Sha256"
      },
      "action": {
        "$ref": "#/$defs/PluginAction"
      },
      "versionKind": {
        "enum": [
          "latest",
          "branch",
          "tag",
          "commit",
          null
        ]
      },
      "version": {
        "type": [
          "string",
          "null"
        ],
        "maxLength": 200
      },
      "snapshotId": {
        "anyOf": [
          {
            "$ref": "#/$defs/ManagedId"
          },
          {
            "type": "null"
          }
        ]
      },
      "directory": {
        "anyOf": [
          {
            "type": "string",
            "pattern": "^[A-Za-z0-9_][A-Za-z0-9_-]{0,99}$"
          },
          {
            "type": "null"
          }
        ]
      },
      "mirror": {
        "type": [
          "string",
          "null"
        ],
        "maxLength": 2048
      },
      "installDependencies": {
        "type": "boolean"
      },
      "trustedOnly": {
        "type": "boolean"
      },
      "confirmed": {
        "const": true
      },
      "confirmedUnknownCompatibility": {
        "type": "boolean"
      },
      "sourceId": {
        "type": [
          "string",
          "null"
        ],
        "pattern": "^[a-z0-9_][a-z0-9_-]{0,95}$"
      }
    },
    "allOf": [
      {
        "if": {
          "properties": {
            "action": {
              "const": "rollback"
            }
          }
        },
        "then": {
          "required": [
            "snapshotId"
          ],
          "properties": {
            "snapshotId": {
              "$ref": "#/$defs/ManagedId"
            }
          }
        },
        "else": {
          "properties": {
            "snapshotId": {
              "type": "null"
            }
          }
        }
      },
      {
        "if": {
          "properties": {
            "action": {
              "enum": [
                "install",
                "update"
              ]
            }
          }
        },
        "then": {
          "properties": {
            "confirmedUnknownCompatibility": {
              "const": true
            }
          }
        },
        "else": {
          "properties": {
            "versionKind": {
              "type": "null"
            },
            "version": {
              "type": "null"
            },
            "mirror": {
              "type": "null"
            }
          }
        }
      },
      {
        "if": {
          "required": [
            "versionKind"
          ],
          "properties": {
            "versionKind": {
              "const": "commit"
            }
          }
        },
        "then": {
          "required": [
            "version"
          ],
          "properties": {
            "version": {
              "$ref": "#/$defs/GitObjectId"
            }
          }
        }
      }
    ]
  },
  "MarketChangeReview": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "marketId",
      "coordinate",
      "type",
      "change",
      "target",
      "mirror",
      "installDependencies",
      "trustedOnly",
      "compatibility",
      "dependencyTrustInherited"
    ],
    "properties": {
      "marketId": {
        "$ref": "#/$defs/Sha256"
      },
      "coordinate": {
        "$ref": "#/$defs/MarketCoordinate"
      },
      "type": {
        "enum": [
          "git",
          "javascript"
        ]
      },
      "change": {
        "$ref": "#/$defs/JsonValue"
      },
      "target": {
        "anyOf": [
          {
            "$ref": "#/$defs/MarketTarget"
          },
          {
            "type": "null"
          }
        ]
      },
      "mirror": {
        "type": [
          "string",
          "null"
        ]
      },
      "installDependencies": {
        "type": "boolean"
      },
      "trustedOnly": {
        "type": "boolean"
      },
      "compatibility": {
        "const": "unknown"
      },
      "dependencyTrustInherited": {
        "const": false
      },
      "sourceId": {
        "type": [
          "string",
          "null"
        ],
        "pattern": "^[a-z0-9_][a-z0-9_-]{0,95}$"
      }
    }
  },
  "MarketChangePlan": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "planId",
      "expiresAt",
      "runtimeIds",
      "review"
    ],
    "properties": {
      "planId": {
        "$ref": "#/$defs/ManagedId"
      },
      "expiresAt": {
        "type": "integer"
      },
      "runtimeIds": {
        "type": "object",
        "additionalProperties": {
          "type": "string"
        }
      },
      "review": {
        "$ref": "#/$defs/MarketChangeReview"
      }
    }
  },
  "MarketReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "operationId",
      "pluginId",
      "marketId",
      "action",
      "state",
      "commit",
      "path",
      "snapshotId",
      "scriptsExecuted",
      "dataRetained",
      "runtimeState",
      "requiresRestart",
      "trust",
      "dependencyStatus"
    ],
    "properties": {
      "operationId": {
        "$ref": "#/$defs/ManagedId"
      },
      "pluginId": {
        "type": "string"
      },
      "marketId": {
        "$ref": "#/$defs/Sha256"
      },
      "action": {
        "$ref": "#/$defs/PluginAction"
      },
      "state": {
        "$ref": "#/$defs/PluginDiskState"
      },
      "commit": {
        "type": [
          "string",
          "null"
        ]
      },
      "sha256": {
        "type": "string"
      },
      "actualSource": {
        "type": "string"
      },
      "path": {
        "type": "string"
      },
      "snapshotId": {
        "type": [
          "string",
          "null"
        ]
      },
      "scriptsExecuted": {
        "const": false
      },
      "dataRetained": {
        "const": true
      },
      "runtimeState": {
        "const": "not_observed"
      },
      "requiresRestart": {
        "const": true
      },
      "trust": {
        "$ref": "#/$defs/MarketTrust"
      },
      "dependencyStatus": {
        "enum": [
          "not_requested",
          "not_required",
          "manual_required",
          "installed_frozen"
        ]
      },
      "sourceId": {
        "type": [
          "string",
          "null"
        ],
        "maxLength": 96
      },
      "coordinate": {
        "$ref": "#/$defs/MarketCoordinate"
      }
    }
  },
  "MarketPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "cursor",
      "hasMore",
      "items"
    ],
    "properties": {
      "cursor": {
        "type": "integer"
      },
      "hasMore": {
        "type": "boolean"
      },
      "items": {
        "type": "array",
        "maxItems": 50,
        "items": {
          "$ref": "#/$defs/MarketItem"
        }
      }
    }
  },
  "MarketDoc": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "file",
      "url",
      "revision",
      "sha256",
      "syncedAt",
      "diagnostics"
    ],
    "properties": {
      "file": {
        "type": "string"
      },
      "url": {
        "type": [
          "string",
          "null"
        ]
      },
      "revision": {
        "type": "string"
      },
      "sha256": {
        "$ref": "#/$defs/Sha256"
      },
      "syncedAt": {
        "type": "integer"
      },
      "diagnostics": {
        "$ref": "#/$defs/JsonValue"
      }
    }
  },
  "MarketSource": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "kind",
      "location",
      "branch",
      "channel",
      "enabled",
      "ttlSeconds",
      "count",
      "lastAttempt",
      "lastSuccess",
      "error",
      "documents"
    ],
    "properties": {
      "id": {
        "type": "string"
      },
      "kind": {
        "enum": [
          "guoba",
          "json",
          "maintainer",
          "personal"
        ]
      },
      "location": {
        "type": "string"
      },
      "branch": {
        "type": "string"
      },
      "channel": {
        "enum": [
          "auto",
          "github",
          "gitee"
        ]
      },
      "enabled": {
        "type": "boolean"
      },
      "ttlSeconds": {
        "type": "integer"
      },
      "count": {
        "type": "integer"
      },
      "lastAttempt": {
        "type": [
          "integer",
          "null"
        ]
      },
      "lastSuccess": {
        "type": [
          "integer",
          "null"
        ]
      },
      "error": {
        "type": [
          "string",
          "null"
        ]
      },
      "documents": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/MarketDoc"
        }
      }
    }
  },
  "MarketSources": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "registryConfigured"
    ],
    "properties": {
      "items": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/MarketSource"
        }
      },
      "registryConfigured": {
        "type": "boolean"
      }
    }
  },
  "MarketSourceInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "kind",
      "location",
      "branch",
      "channel",
      "enabled",
      "ttlSeconds",
      "confirmed"
    ],
    "properties": {
      "id": {
        "type": [
          "string",
          "null"
        ]
      },
      "kind": {
        "enum": [
          "guoba",
          "json"
        ]
      },
      "location": {
        "type": "string",
        "maxLength": 2048
      },
      "branch": {
        "type": "string",
        "maxLength": 100
      },
      "channel": {
        "enum": [
          "auto",
          "github",
          "gitee"
        ]
      },
      "enabled": {
        "type": "boolean"
      },
      "ttlSeconds": {
        "type": "integer",
        "minimum": 900,
        "maximum": 604800
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "MarketSourceAction": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "sourceId",
      "confirmed"
    ],
    "properties": {
      "sourceId": {
        "type": "string"
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "MarketPersonalInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "name",
      "url",
      "javascript",
      "description",
      "categories",
      "confirmed"
    ],
    "properties": {
      "name": {
        "type": "string",
        "maxLength": 256
      },
      "url": {
        "type": "string",
        "maxLength": 2048
      },
      "javascript": {
        "type": "boolean"
      },
      "description": {
        "type": "string",
        "maxLength": 4096
      },
      "categories": {
        "type": "array",
        "maxItems": 12,
        "items": {
          "type": "string"
        }
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "MarketPreference": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "favorite",
      "personalTrust",
      "note"
    ],
    "properties": {
      "id": {
        "$ref": "#/$defs/Sha256"
      },
      "favorite": {
        "type": "boolean"
      },
      "personalTrust": {
        "type": "boolean"
      },
      "note": {
        "type": "string",
        "maxLength": 1024
      }
    }
  },
  "PluginScanInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "confirmed"
    ],
    "properties": {
      "confirmed": {
        "const": true
      }
    }
  },
  "DiskPlugin": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "path",
      "kind",
      "state",
      "managed",
      "loaderCandidate",
      "runtimeState",
      "packageName",
      "version",
      "repository",
      "branch",
      "commit",
      "dirty",
      "dependencies",
      "lifecycleScripts",
      "guobaSupportFile",
      "guobaSupportSha256",
      "snapshotId",
      "issues"
    ],
    "properties": {
      "id": {
        "type": "string"
      },
      "path": {
        "type": "string"
      },
      "kind": {
        "type": "string"
      },
      "state": {
        "$ref": "#/$defs/PluginDiskState"
      },
      "managed": {
        "type": "boolean"
      },
      "loaderCandidate": {
        "type": [
          "boolean",
          "null"
        ]
      },
      "runtimeState": {
        "enum": [
          "not_observed",
          "unknown",
          "loaded",
          "failed"
        ],
        "description": "not_observed means no matching fresh Bridge observation; unknown is an explicit runtime observation. Disk presence does not prove load success."
      },
      "packageName": {
        "type": [
          "string",
          "null"
        ]
      },
      "version": {
        "type": [
          "string",
          "null"
        ]
      },
      "repository": {
        "type": [
          "string",
          "null"
        ]
      },
      "branch": {
        "type": [
          "string",
          "null"
        ]
      },
      "commit": {
        "type": [
          "string",
          "null"
        ]
      },
      "dirty": {
        "type": [
          "boolean",
          "null"
        ]
      },
      "sha256": {
        "type": [
          "string",
          "null"
        ]
      },
      "dependencies": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "lifecycleScripts": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "guobaSupportFile": {
        "type": [
          "string",
          "null"
        ]
      },
      "guobaSupportSha256": {
        "anyOf": [
          {
            "$ref": "#/$defs/Sha256"
          },
          {
            "type": "null"
          }
        ]
      },
      "snapshotId": {
        "anyOf": [
          {
            "$ref": "#/$defs/ManagedId"
          },
          {
            "type": "null"
          }
        ]
      },
      "issues": {
        "type": "array",
        "items": {
          "type": "string"
        }
      }
    }
  },
  "PluginInventory": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "bridgeFresh"
    ],
    "properties": {
      "items": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/DiskPlugin"
        }
      },
      "bridgeFresh": {
        "type": "boolean"
      }
    }
  },
  "PluginChangeInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "pluginId",
      "action"
    ],
    "properties": {
      "pluginId": {
        "$ref": "#/$defs/PluginId"
      },
      "action": {
        "$ref": "#/$defs/PluginAction"
      },
      "commit": {
        "anyOf": [
          {
            "$ref": "#/$defs/GitObjectId"
          },
          {
            "type": "null"
          }
        ]
      },
      "snapshotId": {
        "anyOf": [
          {
            "$ref": "#/$defs/ManagedId"
          },
          {
            "type": "null"
          }
        ]
      }
    },
    "allOf": [
      {
        "if": {
          "properties": {
            "action": {
              "enum": [
                "install",
                "update"
              ]
            }
          }
        },
        "then": {
          "required": [
            "commit"
          ],
          "properties": {
            "commit": {
              "$ref": "#/$defs/GitObjectId"
            }
          }
        },
        "else": {
          "properties": {
            "commit": {
              "type": "null"
            }
          }
        }
      },
      {
        "if": {
          "properties": {
            "action": {
              "const": "rollback"
            }
          }
        },
        "then": {
          "required": [
            "snapshotId"
          ],
          "properties": {
            "snapshotId": {
              "$ref": "#/$defs/ManagedId"
            }
          }
        },
        "else": {
          "properties": {
            "snapshotId": {
              "type": "null"
            }
          }
        }
      }
    ]
  },
  "ProjectPlanApply": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "planId",
      "confirmed"
    ],
    "properties": {
      "planId": {
        "$ref": "#/$defs/ManagedId"
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "PluginChangeReview": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "operationId",
      "request",
      "framework",
      "target",
      "repository",
      "source",
      "requiresGit",
      "warnings"
    ],
    "properties": {
      "operationId": {
        "$ref": "#/$defs/ManagedId"
      },
      "request": {
        "$ref": "#/$defs/PluginChangeInput"
      },
      "framework": {
        "enum": [
          "trss",
          "miao"
        ]
      },
      "target": {
        "type": "string"
      },
      "repository": {
        "type": "string"
      },
      "source": {
        "anyOf": [
          {
            "$ref": "#/$defs/PluginCatalogVersion"
          },
          {
            "type": "null"
          }
        ]
      },
      "requiresGit": {
        "type": "boolean"
      },
      "warnings": {
        "type": "array",
        "items": {
          "type": "string"
        }
      }
    }
  },
  "PluginChangePlan": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "planId",
      "expiresAt",
      "runtimeIds",
      "review"
    ],
    "properties": {
      "planId": {
        "$ref": "#/$defs/ManagedId"
      },
      "expiresAt": {
        "type": "integer",
        "minimum": 0
      },
      "runtimeIds": {
        "type": "object",
        "additionalProperties": {
          "$ref": "#/$defs/ManagedId"
        }
      },
      "review": {
        "$ref": "#/$defs/PluginChangeReview"
      }
    }
  },
  "PluginChangeReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "operationId",
      "pluginId",
      "action",
      "state",
      "commit",
      "path",
      "snapshotId",
      "scriptsExecuted",
      "dataRetained"
    ],
    "properties": {
      "operationId": {
        "$ref": "#/$defs/ManagedId"
      },
      "pluginId": {
        "$ref": "#/$defs/PluginId"
      },
      "action": {
        "$ref": "#/$defs/PluginAction"
      },
      "state": {
        "$ref": "#/$defs/PluginDiskState"
      },
      "commit": {
        "$ref": "#/$defs/GitObjectId"
      },
      "path": {
        "type": "string"
      },
      "snapshotId": {
        "anyOf": [
          {
            "$ref": "#/$defs/ManagedId"
          },
          {
            "type": "null"
          }
        ]
      },
      "scriptsExecuted": {
        "const": false
      },
      "dataRetained": {
        "type": "boolean"
      }
    }
  },
  "DependencyMode": {
    "enum": [
      "offline",
      "officialRegistry"
    ]
  },
  "DependencyPlanInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "mode"
    ],
    "properties": {
      "mode": {
        "$ref": "#/$defs/DependencyMode"
      },
      "packagePath": {
        "anyOf": [
          {
            "$ref": "#/$defs/ProjectRelativePath"
          },
          {
            "type": "null"
          }
        ]
      }
    }
  },
  "ProjectRelativePath": {
    "type": "string",
    "minLength": 1,
    "maxLength": 2048,
    "pattern": "^[^/\\\\:\\u0000-\\u001f\\u007f-\\u009f]+(?:/[^/\\\\:\\u0000-\\u001f\\u007f-\\u009f]+)*$",
    "not": {
      "pattern": "[. ](?:/|$)"
    },
    "description": "Project-relative ordinary path with forward slash separators, no traversal, empty components, backslashes, colon, control characters or trailing dots/spaces. Server and Mock also enforce the 2048 UTF-8 byte bound. Native path identity checks cannot be replaced by this Schema."
  },
  "DependencyChangeReview": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "revision",
      "scope",
      "mode",
      "packagePath",
      "packages",
      "packageManager",
      "nodeVersion",
      "pnpmVersion",
      "lockfileSha256",
      "registryPackages",
      "lifecycleScripts",
      "warnings"
    ],
    "properties": {
      "revision": {
        "$ref": "#/$defs/Sha256"
      },
      "scope": {
        "enum": [
          "root",
          "workspace",
          "plugin"
        ]
      },
      "mode": {
        "$ref": "#/$defs/DependencyMode"
      },
      "packagePath": {
        "type": [
          "string",
          "null"
        ]
      },
      "packages": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "packageManager": {
        "type": "string"
      },
      "nodeVersion": {
        "type": "string"
      },
      "pnpmVersion": {
        "type": "string"
      },
      "lockfileSha256": {
        "$ref": "#/$defs/Sha256"
      },
      "registryPackages": {
        "type": "integer",
        "minimum": 0
      },
      "lifecycleScripts": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "warnings": {
        "type": "array",
        "items": {
          "type": "string"
        }
      }
    }
  },
  "DependencyChangePlan": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "planId",
      "expiresAt",
      "runtimeIds",
      "review"
    ],
    "properties": {
      "planId": {
        "$ref": "#/$defs/ManagedId"
      },
      "expiresAt": {
        "type": "integer",
        "minimum": 0
      },
      "runtimeIds": {
        "type": "object",
        "additionalProperties": {
          "$ref": "#/$defs/ManagedId"
        }
      },
      "review": {
        "$ref": "#/$defs/DependencyChangeReview"
      }
    }
  },
  "DependencyInstallReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "planRevision",
      "lockfileSha256",
      "installedPaths",
      "scriptsExecuted",
      "reused"
    ],
    "properties": {
      "planRevision": {
        "$ref": "#/$defs/Sha256"
      },
      "lockfileSha256": {
        "$ref": "#/$defs/Sha256"
      },
      "installedPaths": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "scriptsExecuted": {
        "const": false
      },
      "reused": {
        "type": "boolean"
      }
    }
  },
  "GuobaGrant": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "pluginId",
      "sha256",
      "allowSecrets"
    ],
    "properties": {
      "pluginId": {
        "$ref": "#/$defs/PluginId"
      },
      "sha256": {
        "$ref": "#/$defs/Sha256"
      },
      "allowSecrets": {
        "type": "boolean"
      }
    }
  },
  "GuobaGrants": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 16,
        "items": {
          "$ref": "#/$defs/GuobaGrant"
        }
      }
    }
  },
  "GuobaGrantInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "pluginId",
      "sha256",
      "confirmed",
      "allowSecrets",
      "confirmedSensitive",
      "enabled"
    ],
    "properties": {
      "pluginId": {
        "$ref": "#/$defs/PluginId"
      },
      "sha256": {
        "$ref": "#/$defs/Sha256"
      },
      "confirmed": {
        "const": true
      },
      "allowSecrets": {
        "type": "boolean"
      },
      "confirmedSensitive": {
        "type": "boolean"
      },
      "enabled": {
        "type": "boolean"
      }
    },
    "if": {
      "properties": {
        "allowSecrets": {
          "const": true
        }
      }
    },
    "then": {
      "properties": {
        "confirmedSensitive": {
          "const": true
        },
        "enabled": {
          "const": true
        }
      }
    }
  },
  "GuobaGrantReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "pluginId",
      "sha256",
      "enabled",
      "allowSecrets"
    ],
    "properties": {
      "pluginId": {
        "$ref": "#/$defs/PluginId"
      },
      "sha256": {
        "$ref": "#/$defs/Sha256"
      },
      "enabled": {
        "type": "boolean"
      },
      "allowSecrets": {
        "type": "boolean"
      }
    }
  },
  "GuobaSelection": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "pluginId"
    ],
    "properties": {
      "pluginId": {
        "$ref": "#/$defs/PluginId"
      }
    }
  },
  "GuobaFieldId": {
    "type": "string",
    "maxLength": 128,
    "pattern": "^(?:(?!(?:__proto__|constructor|prototype)(?:\\.|$))[A-Za-z0-9_-]+\\.){0,7}(?!(?:__proto__|constructor|prototype)$)[A-Za-z0-9_-]+$"
  },
  "GuobaJson": {
    "anyOf": [
      {
        "type": "null"
      },
      {
        "type": "boolean"
      },
      {
        "type": "number"
      },
      {
        "type": "string",
        "maxLength": 4096
      },
      {
        "type": "array",
        "maxItems": 128,
        "items": {
          "$ref": "#/$defs/GuobaJson"
        }
      },
      {
        "type": "object",
        "maxProperties": 128,
        "propertyNames": {
          "$ref": "#/$defs/GuobaFieldId"
        },
        "additionalProperties": {
          "$ref": "#/$defs/GuobaJson"
        }
      }
    ]
  },
  "GuobaValues": {
    "type": "object",
    "maxProperties": 128,
    "propertyNames": {
      "$ref": "#/$defs/GuobaFieldId"
    },
    "additionalProperties": {
      "$ref": "#/$defs/GuobaJson"
    }
  },
  "GuobaChanges": {
    "type": "object",
    "maxProperties": 64,
    "propertyNames": {
      "$ref": "#/$defs/GuobaFieldId"
    },
    "additionalProperties": {
      "$ref": "#/$defs/GuobaJson"
    }
  },
  "GuobaValidationInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "pluginId",
      "changes"
    ],
    "properties": {
      "pluginId": {
        "$ref": "#/$defs/PluginId"
      },
      "changes": {
        "$ref": "#/$defs/GuobaChanges"
      }
    }
  },
  "GuobaTarget": {
    "enum": [
      "options",
      "visible",
      "required",
      "validator"
    ]
  },
  "GuobaResolveInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "pluginId",
      "changes",
      "field",
      "target"
    ],
    "properties": {
      "pluginId": {
        "$ref": "#/$defs/PluginId"
      },
      "changes": {
        "$ref": "#/$defs/GuobaChanges"
      },
      "field": {
        "$ref": "#/$defs/GuobaFieldId"
      },
      "target": {
        "$ref": "#/$defs/GuobaTarget"
      }
    }
  },
  "GuobaSaveInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "pluginId",
      "changes",
      "revision",
      "confirmed",
      "confirmedSensitive"
    ],
    "properties": {
      "pluginId": {
        "$ref": "#/$defs/PluginId"
      },
      "changes": {
        "$ref": "#/$defs/GuobaChanges",
        "type": "object",
        "minProperties": 1
      },
      "revision": {
        "$ref": "#/$defs/Sha256"
      },
      "confirmed": {
        "const": true
      },
      "confirmedSensitive": {
        "type": "boolean"
      }
    }
  },
  "GuobaOption": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "label",
      "value",
      "disabled"
    ],
    "properties": {
      "label": {
        "type": "string"
      },
      "value": {
        "anyOf": [
          {
            "type": "string"
          },
          {
            "type": "number"
          },
          {
            "type": "boolean"
          }
        ]
      },
      "disabled": {
        "type": "boolean"
      }
    }
  },
  "GuobaField": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "component",
      "label",
      "description",
      "link",
      "defaultValue",
      "sensitive",
      "readOnly",
      "visible",
      "required",
      "options",
      "dynamic",
      "dependsOn",
      "constraints",
      "unsupportedReason"
    ],
    "properties": {
      "id": {
        "anyOf": [
          {
            "$ref": "#/$defs/GuobaFieldId"
          },
          {
            "type": "null"
          }
        ]
      },
      "component": {
        "enum": [
          "input",
          "textarea",
          "number",
          "password",
          "switch",
          "select",
          "multi-select",
          "radio",
          "array",
          "object",
          "group",
          "color",
          "slider",
          "date",
          "unsupported"
        ]
      },
      "label": {
        "type": "string"
      },
      "description": {
        "type": [
          "string",
          "null"
        ]
      },
      "link": {
        "type": [
          "string",
          "null"
        ],
        "pattern": "^https://[^@?#\\s]+$"
      },
      "defaultValue": {
        "$ref": "#/$defs/GuobaJson"
      },
      "sensitive": {
        "type": "boolean"
      },
      "readOnly": {
        "type": "boolean"
      },
      "visible": {
        "type": "boolean"
      },
      "required": {
        "type": "boolean"
      },
      "options": {
        "type": [
          "array",
          "null"
        ],
        "maxItems": 64,
        "items": {
          "$ref": "#/$defs/GuobaOption"
        }
      },
      "dynamic": {
        "type": "array",
        "uniqueItems": true,
        "items": {
          "$ref": "#/$defs/GuobaTarget"
        }
      },
      "dependsOn": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/GuobaFieldId"
        }
      },
      "constraints": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "min",
          "max",
          "step",
          "minLength",
          "maxLength"
        ],
        "properties": {
          "min": {
            "type": [
              "number",
              "null"
            ]
          },
          "max": {
            "type": [
              "number",
              "null"
            ]
          },
          "step": {
            "type": [
              "number",
              "null"
            ]
          },
          "minLength": {
            "type": [
              "integer",
              "null"
            ]
          },
          "maxLength": {
            "type": [
              "integer",
              "null"
            ]
          }
        }
      },
      "unsupportedReason": {
        "type": [
          "string",
          "null"
        ]
      }
    }
  },
  "GuobaForm": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "version",
      "plugin",
      "fields",
      "writable"
    ],
    "properties": {
      "version": {
        "const": 1
      },
      "plugin": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "id",
          "title",
          "description",
          "link"
        ],
        "properties": {
          "id": {
            "$ref": "#/$defs/PluginId"
          },
          "title": {
            "type": "string"
          },
          "description": {
            "type": [
              "string",
              "null"
            ]
          },
          "link": {
            "type": [
              "string",
              "null"
            ],
            "pattern": "^https://[^@?#\\s]+$"
          }
        }
      },
      "fields": {
        "type": "array",
        "maxItems": 128,
        "items": {
          "$ref": "#/$defs/GuobaField"
        }
      },
      "writable": {
        "type": "boolean"
      }
    }
  },
  "GuobaConfig": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "values",
      "masked",
      "revision"
    ],
    "properties": {
      "values": {
        "$ref": "#/$defs/GuobaValues"
      },
      "masked": {
        "type": "array",
        "maxItems": 128,
        "items": {
          "$ref": "#/$defs/GuobaFieldId"
        }
      },
      "revision": {
        "$ref": "#/$defs/Sha256"
      }
    }
  },
  "GuobaValidation": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "valid",
      "issues"
    ],
    "properties": {
      "valid": {
        "type": "boolean"
      },
      "issues": {
        "type": "array",
        "maxItems": 192,
        "items": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "field",
            "code"
          ],
          "properties": {
            "field": {
              "$ref": "#/$defs/GuobaFieldId"
            },
            "code": {
              "enum": [
                "unknown_field",
                "read_only",
                "sensitive_structure",
                "secret_authorization",
                "hidden",
                "required",
                "type",
                "range",
                "step",
                "option",
                "format",
                "length",
                "validator"
              ]
            }
          }
        }
      }
    }
  },
  "GuobaResolution": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "field",
      "target",
      "value"
    ],
    "properties": {
      "field": {
        "$ref": "#/$defs/GuobaFieldId"
      },
      "target": {
        "$ref": "#/$defs/GuobaTarget"
      },
      "value": {
        "anyOf": [
          {
            "type": "boolean"
          },
          {
            "type": "array",
            "maxItems": 64,
            "items": {
              "$ref": "#/$defs/GuobaOption"
            }
          }
        ]
      }
    },
    "if": {
      "properties": {
        "target": {
          "const": "options"
        }
      }
    },
    "then": {
      "properties": {
        "value": {
          "type": "array"
        }
      }
    },
    "else": {
      "properties": {
        "value": {
          "type": "boolean"
        }
      }
    }
  },
  "GuobaSaveReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "status",
      "restart"
    ],
    "properties": {
      "status": {
        "const": "saved"
      },
      "restart": {
        "const": "unknown"
      }
    }
  },
  "ConfigEditReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "sha256",
      "backupId",
      "changed",
      "editMode"
    ],
    "properties": {
      "sha256": {
        "$ref": "#/$defs/Sha256"
      },
      "backupId": {
        "anyOf": [
          {
            "$ref": "#/$defs/ManagedId"
          },
          {
            "type": "null"
          }
        ]
      },
      "changed": {
        "type": "boolean"
      },
      "editMode": {
        "const": "text"
      }
    }
  },
  "ConfigDocumentTarget": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "confirmedSensitive"
    ],
    "properties": {
      "path": {
        "type": "string",
        "minLength": 1,
        "maxLength": 256
      },
      "confirmedSensitive": {
        "const": true
      }
    }
  },
  "ConfigDocumentEdit": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "confirmedSensitive",
      "expectedSha256",
      "content",
      "allowFormatChange"
    ],
    "properties": {
      "path": {
        "type": "string",
        "minLength": 1,
        "maxLength": 256
      },
      "confirmedSensitive": {
        "const": true
      },
      "expectedSha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "content": {
        "type": "string",
        "maxLength": 8192,
        "description": "Bounded in UTF-8 bytes by the owner. Include BOM and all line endings verbatim."
      },
      "allowFormatChange": {
        "type": "boolean"
      }
    }
  },
  "ConfigDocumentWrite": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "confirmed",
      "edit"
    ],
    "properties": {
      "confirmed": {
        "const": true
      },
      "edit": {
        "$ref": "#/$defs/ConfigDocumentEdit"
      }
    }
  },
  "ConfigDocumentRestore": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "confirmed",
      "confirmedSensitive",
      "backupId",
      "expectedSha256"
    ],
    "properties": {
      "confirmed": {
        "const": true
      },
      "confirmedSensitive": {
        "const": true
      },
      "backupId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "expectedSha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      }
    }
  },
  "ConfigTextFormat": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "encoding",
      "utf8Bom",
      "lineEndings"
    ],
    "properties": {
      "encoding": {
        "const": "utf-8"
      },
      "utf8Bom": {
        "type": "boolean"
      },
      "lineEndings": {
        "enum": [
          "crlf",
          "lf",
          "cr",
          "none",
          "mixed"
        ]
      }
    }
  },
  "ConfigDocument": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "syntax",
      "editMode",
      "content",
      "sha256",
      "format",
      "syntaxValid"
    ],
    "properties": {
      "path": {
        "type": "string",
        "minLength": 1,
        "maxLength": 256
      },
      "syntax": {
        "enum": [
          "yaml",
          "json",
          "toml"
        ]
      },
      "editMode": {
        "const": "text"
      },
      "content": {
        "type": "string",
        "maxLength": 8192
      },
      "sha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "format": {
        "$ref": "#/$defs/ConfigTextFormat"
      },
      "syntaxValid": {
        "type": "boolean"
      }
    }
  },
  "ConfigDocumentPreview": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "editMode",
      "previousSha256",
      "sha256",
      "previousFormat",
      "format",
      "changed"
    ],
    "properties": {
      "editMode": {
        "const": "text"
      },
      "previousSha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "sha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "previousFormat": {
        "$ref": "#/$defs/ConfigTextFormat"
      },
      "format": {
        "$ref": "#/$defs/ConfigTextFormat"
      },
      "changed": {
        "type": "boolean"
      }
    }
  },
  "ConfigDocumentBackup": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "backupId",
      "sha256",
      "replacementSha256",
      "applied",
      "createdAt"
    ],
    "properties": {
      "backupId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "sha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "replacementSha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "applied": {
        "type": "boolean"
      },
      "createdAt": {
        "type": "integer",
        "minimum": 0
      }
    }
  },
  "ConfigDocumentHistory": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 128,
        "items": {
          "$ref": "#/$defs/ConfigDocumentBackup"
        }
      }
    }
  },
  "FrameworkConfigField": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "key",
      "category",
      "kind",
      "description",
      "default",
      "value",
      "source",
      "valid",
      "sensitive",
      "activation"
    ],
    "properties": {
      "path": {
        "type": "string",
        "maxLength": 256
      },
      "key": {
        "type": "string",
        "maxLength": 128
      },
      "category": {
        "enum": [
          "logging",
          "browser",
          "owners",
          "basic",
          "groups",
          "redis",
          "adapter"
        ]
      },
      "kind": {
        "enum": [
          "log_level",
          "nullable_integer",
          "nullable_string",
          "account_list",
          "boolean",
          "integer",
          "port"
        ]
      },
      "description": {
        "type": "string",
        "maxLength": 256
      },
      "default": {
        "oneOf": [
          {
            "type": "string"
          },
          {
            "type": "boolean"
          },
          {
            "type": "integer"
          },
          {
            "type": "null"
          }
        ]
      },
      "value": {
        "oneOf": [
          {
            "type": "string"
          },
          {
            "type": "boolean"
          },
          {
            "type": "integer"
          },
          {
            "type": "null"
          }
        ]
      },
      "source": {
        "enum": [
          "override",
          "default",
          "missing"
        ]
      },
      "valid": {
        "type": [
          "boolean",
          "null"
        ]
      },
      "sensitive": {
        "type": "boolean"
      },
      "activation": {
        "enum": [
          "unknown",
          "restart_required"
        ]
      }
    }
  },
  "DiagnosticCheck": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "status",
      "code",
      "confidence",
      "evidence",
      "suggestion"
    ],
    "properties": {
      "id": {
        "enum": [
          "node",
          "pnpm",
          "git",
          "redis",
          "browser",
          "fonts",
          "abi",
          "nativeModules",
          "projectAccess",
          "configuration",
          "disk",
          "port",
          "databaseOwner",
          "process",
          "bridge",
          "logs",
          "proxy",
          "mirrors"
        ]
      },
      "status": {
        "enum": [
          "ok",
          "issue",
          "unknown"
        ]
      },
      "code": {
        "type": "string",
        "pattern": "^[A-Z][A-Z_]{1,63}$"
      },
      "confidence": {
        "enum": [
          "verified",
          "observed",
          "recorded",
          "unknown"
        ]
      },
      "evidence": {
        "anyOf": [
          {
            "type": "boolean"
          },
          {
            "type": "integer",
            "minimum": 0,
            "maximum": 9007199254740991
          },
          {
            "type": "null"
          }
        ]
      },
      "suggestion": {
        "enum": [
          "reviewRuntimeInventory",
          "reviewNativeModuleCompatibility",
          "reviewProjectAccess",
          "reviewProjectConfiguration",
          "reviewStorageCapacity",
          "useAutomaticManagedDatabasePort",
          "reviewSupervisorState",
          "reviewBridgeConnectivity",
          "reviewLogsLocally",
          "reviewNetworkSettings",
          null
        ]
      }
    }
  },
  "DiagnosticReport": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "schemaVersion",
      "capturedAt",
      "checks"
    ],
    "properties": {
      "schemaVersion": {
        "const": 1
      },
      "capturedAt": {
        "type": "integer",
        "minimum": 0
      },
      "checks": {
        "type": "array",
        "minItems": 1,
        "maxItems": 24,
        "items": {
          "$ref": "#/$defs/DiagnosticCheck"
        }
      }
    }
  },
  "DiagnosticRepairPlan": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "action",
      "expectedRevision",
      "expiresAt",
      "currentPort",
      "proposedPort",
      "token"
    ],
    "properties": {
      "action": {
        "const": "useAutomaticManagedDatabasePort"
      },
      "expectedRevision": {
        "type": "integer",
        "minimum": 0
      },
      "expiresAt": {
        "type": "integer",
        "minimum": 0
      },
      "currentPort": {
        "type": "integer",
        "minimum": 1,
        "maximum": 65535
      },
      "proposedPort": {
        "const": 0
      },
      "token": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      }
    }
  },
  "InstanceDiagnostics": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "report",
      "repairPlan"
    ],
    "properties": {
      "report": {
        "$ref": "#/$defs/DiagnosticReport"
      },
      "repairPlan": {
        "anyOf": [
          {
            "$ref": "#/$defs/DiagnosticRepairPlan"
          },
          {
            "type": "null"
          }
        ]
      }
    }
  },
  "DiagnosticRepairInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "expectedRevision",
      "expiresAt",
      "token",
      "confirmed"
    ],
    "properties": {
      "expectedRevision": {
        "type": "integer",
        "minimum": 0
      },
      "expiresAt": {
        "type": "integer",
        "minimum": 0
      },
      "token": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "DiagnosticRepairReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "action",
      "revision",
      "port"
    ],
    "properties": {
      "action": {
        "const": "useAutomaticManagedDatabasePort"
      },
      "revision": {
        "type": "integer",
        "minimum": 1
      },
      "port": {
        "const": 0
      }
    }
  },
  "LevelDbInspectInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path"
    ],
    "properties": {
      "path": {
        "type": "string",
        "pattern": "^data/.+-leveldb$",
        "maxLength": 4096
      }
    }
  },
  "LevelDbInspection": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "layout",
      "lockState",
      "lockEvidence",
      "access"
    ],
    "properties": {
      "layout": {
        "const": "leveldbManifestPointer"
      },
      "lockState": {
        "enum": [
          "busy",
          "notObserved",
          "unknown"
        ]
      },
      "lockEvidence": {
        "enum": [
          "windowsSharingConflict",
          "posixRecordLock",
          "noConflictAtProbeTime",
          "lockFileUnavailable"
        ]
      },
      "access": {
        "const": "inspectionOnly"
      }
    }
  },
  "InstanceRedisStatus": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "provider",
      "ownership",
      "state",
      "reason",
      "observedAt",
      "info"
    ],
    "properties": {
      "provider": {
        "const": "redis"
      },
      "ownership": {
        "enum": [
          "managed",
          "external",
          "disabled"
        ]
      },
      "state": {
        "enum": [
          "online",
          "offline",
          "unreachable",
          "unsupported",
          "disabled"
        ]
      },
      "reason": {
        "enum": [
          "notRunning",
          "healthFailed",
          "platformNotVerified",
          "externalOwnership",
          "databaseDisabled",
          null
        ]
      },
      "observedAt": {
        "type": "integer",
        "minimum": 0
      },
      "info": {
        "anyOf": [
          {
            "$ref": "#/$defs/RedisInfo"
          },
          {
            "type": "null"
          }
        ]
      }
    }
  },
  "RedisInfo": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "version",
      "port",
      "pid",
      "uptimeSeconds",
      "memory",
      "clients",
      "persistence",
      "databases"
    ],
    "properties": {
      "version": {
        "type": "string",
        "minLength": 1,
        "maxLength": 64
      },
      "port": {
        "type": "integer",
        "minimum": 1,
        "maximum": 65535
      },
      "pid": {
        "type": "integer",
        "minimum": 1
      },
      "uptimeSeconds": {
        "type": "integer",
        "minimum": 0
      },
      "memory": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "usedBytes",
          "peakBytes",
          "residentBytes",
          "limitBytes"
        ],
        "properties": {
          "usedBytes": {
            "type": "integer",
            "minimum": 0
          },
          "peakBytes": {
            "type": "integer",
            "minimum": 0
          },
          "residentBytes": {
            "type": "integer",
            "minimum": 0
          },
          "limitBytes": {
            "type": "integer",
            "minimum": 0
          }
        }
      },
      "clients": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "connected",
          "blocked"
        ],
        "properties": {
          "connected": {
            "type": "integer",
            "minimum": 0
          },
          "blocked": {
            "type": "integer",
            "minimum": 0
          }
        }
      },
      "persistence": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "loading",
          "rdbSaveInProgress",
          "rdbLastSaveOk",
          "rdbLastSaveAtSeconds",
          "rdbChangesSinceLastSave",
          "aofEnabled",
          "aofRewriteInProgress",
          "aofLastWriteOk"
        ],
        "properties": {
          "loading": {
            "type": "boolean"
          },
          "rdbSaveInProgress": {
            "type": "boolean"
          },
          "rdbLastSaveOk": {
            "type": "boolean"
          },
          "rdbLastSaveAtSeconds": {
            "type": "integer",
            "minimum": 0
          },
          "rdbChangesSinceLastSave": {
            "type": "integer",
            "minimum": 0
          },
          "aofEnabled": {
            "type": "boolean"
          },
          "aofRewriteInProgress": {
            "type": "boolean"
          },
          "aofLastWriteOk": {
            "type": [
              "boolean",
              "null"
            ]
          }
        }
      },
      "databases": {
        "type": "array",
        "maxItems": 16,
        "items": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "index",
            "keys",
            "expiringKeys"
          ],
          "properties": {
            "index": {
              "$ref": "#/$defs/RedisDatabaseIndex"
            },
            "keys": {
              "type": "integer",
              "minimum": 0
            },
            "expiringKeys": {
              "type": "integer",
              "minimum": 0
            }
          }
        }
      }
    }
  },
  "RedisDatabaseIndex": {
    "type": "integer",
    "minimum": 0,
    "maximum": 15,
    "default": 0
  },
  "RedisCursor": {
    "anyOf": [
      {
        "type": "string",
        "minLength": 1,
        "maxLength": 256
      },
      {
        "type": "null"
      }
    ]
  },
  "RedisKeyHex": {
    "type": "string",
    "pattern": "^(?:[a-f0-9]{2})*$",
    "maxLength": 2048
  },
  "RedisScanInput": {
    "type": "object",
    "additionalProperties": false,
    "properties": {
      "database": {
        "$ref": "#/$defs/RedisDatabaseIndex"
      },
      "cursor": {
        "$ref": "#/$defs/RedisCursor"
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 16,
        "default": 8
      }
    }
  },
  "RedisReadInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "keyHex"
    ],
    "properties": {
      "database": {
        "$ref": "#/$defs/RedisDatabaseIndex"
      },
      "cursor": {
        "$ref": "#/$defs/RedisCursor"
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 16,
        "default": 8
      },
      "keyHex": {
        "$ref": "#/$defs/RedisKeyHex"
      }
    }
  },
  "RedisKey": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "keyHex",
      "keyType",
      "ttlMilliseconds"
    ],
    "properties": {
      "keyHex": {
        "$ref": "#/$defs/RedisKeyHex"
      },
      "keyType": {
        "enum": [
          "none",
          "string",
          "hash",
          "list",
          "set",
          "zset",
          "unsupported"
        ]
      },
      "ttlMilliseconds": {
        "type": "string",
        "pattern": "^(?:-2|-1|[0-9]+)$",
        "description": "Decimal PTTL; -2 missing, -1 persistent."
      }
    }
  },
  "RedisKeyPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "database",
      "keys",
      "omittedEntries",
      "nextCursor"
    ],
    "properties": {
      "database": {
        "$ref": "#/$defs/RedisDatabaseIndex"
      },
      "keys": {
        "type": "array",
        "maxItems": 16,
        "items": {
          "$ref": "#/$defs/RedisKey"
        }
      },
      "omittedEntries": {
        "type": "integer",
        "minimum": 0
      },
      "nextCursor": {
        "$ref": "#/$defs/RedisCursor"
      }
    }
  },
  "RedisValuePage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "database",
      "key",
      "entries",
      "omittedEntries",
      "nextCursor"
    ],
    "properties": {
      "database": {
        "$ref": "#/$defs/RedisDatabaseIndex"
      },
      "key": {
        "$ref": "#/$defs/RedisKey"
      },
      "entries": {
        "type": "array",
        "maxItems": 16,
        "items": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "fieldHex",
            "valueHex",
            "score"
          ],
          "properties": {
            "fieldHex": {
              "anyOf": [
                {
                  "type": "string",
                  "pattern": "^(?:[a-f0-9]{2})*$",
                  "maxLength": 8192
                },
                {
                  "type": "null"
                }
              ]
            },
            "valueHex": {
              "type": "string",
              "pattern": "^(?:[a-f0-9]{2})*$",
              "maxLength": 8192
            },
            "score": {
              "anyOf": [
                {
                  "type": "string",
                  "minLength": 1,
                  "maxLength": 64
                },
                {
                  "type": "null"
                }
              ]
            }
          }
        }
      },
      "omittedEntries": {
        "type": "integer",
        "minimum": 0
      },
      "nextCursor": {
        "$ref": "#/$defs/RedisCursor"
      }
    }
  },
  "RedisWriteChange": {
    "oneOf": [
      {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "keyHex",
          "action",
          "valueHex"
        ],
        "properties": {
          "database": {
            "$ref": "#/$defs/RedisDatabaseIndex"
          },
          "keyHex": {
            "$ref": "#/$defs/RedisKeyHex"
          },
          "action": {
            "const": "replaceString"
          },
          "valueHex": {
            "type": "string",
            "pattern": "^(?:[a-f0-9]{2})*$",
            "maxLength": 8192
          }
        }
      },
      {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "keyHex",
          "action"
        ],
        "properties": {
          "database": {
            "$ref": "#/$defs/RedisDatabaseIndex"
          },
          "keyHex": {
            "$ref": "#/$defs/RedisKeyHex"
          },
          "action": {
            "const": "deleteString"
          },
          "valueHex": {
            "type": "null"
          }
        }
      }
    ]
  },
  "RedisWritePreview": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "database",
      "keyHex",
      "action",
      "previousBytes",
      "plannedBytes",
      "ttlPreserved",
      "expiresAt",
      "token"
    ],
    "properties": {
      "database": {
        "$ref": "#/$defs/RedisDatabaseIndex"
      },
      "keyHex": {
        "$ref": "#/$defs/RedisKeyHex"
      },
      "action": {
        "enum": [
          "replaceString",
          "deleteString"
        ]
      },
      "previousBytes": {
        "type": "integer",
        "minimum": 0,
        "maximum": 4096
      },
      "plannedBytes": {
        "anyOf": [
          {
            "type": "integer",
            "minimum": 0,
            "maximum": 4096
          },
          {
            "type": "null"
          }
        ]
      },
      "ttlPreserved": {
        "type": "boolean"
      },
      "expiresAt": {
        "type": "integer",
        "minimum": 0
      },
      "token": {
        "type": "string",
        "pattern": "^[a-f0-9]{96}$"
      }
    }
  },
  "RedisWriteInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "change",
      "token",
      "expiresAt",
      "confirmed"
    ],
    "properties": {
      "change": {
        "$ref": "#/$defs/RedisWriteChange"
      },
      "token": {
        "type": "string",
        "pattern": "^[a-f0-9]{96}$"
      },
      "expiresAt": {
        "type": "integer",
        "minimum": 0
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "RedisWriteReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "receiptId",
      "outcome"
    ],
    "properties": {
      "receiptId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "outcome": {
        "enum": [
          "unknown",
          "applied",
          "conflict"
        ]
      }
    }
  },
  "ResourceSample": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "seq",
      "sessionId",
      "timestamp",
      "processCount",
      "residentBytes",
      "cpuTimeMs",
      "cpuCores",
      "processUptimeMs",
      "complete",
      "limitations",
      "bridgeState",
      "bridgeSampleAt",
      "node",
      "accounts",
      "plugins",
      "ready",
      "projectAvailableBytes",
      "redisMemoryBytes"
    ],
    "properties": {
      "seq": {
        "type": "integer",
        "minimum": 1
      },
      "sessionId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "timestamp": {
        "type": "integer",
        "minimum": 0
      },
      "processCount": {
        "type": "integer",
        "minimum": 0
      },
      "residentBytes": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      },
      "cpuTimeMs": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      },
      "cpuCores": {
        "type": [
          "number",
          "null"
        ],
        "minimum": 0
      },
      "processUptimeMs": {
        "type": "integer",
        "minimum": 0
      },
      "complete": {
        "type": "boolean"
      },
      "limitations": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "bridgeState": {
        "enum": [
          "unavailable",
          "connecting",
          "fresh",
          "stale",
          "incompatible"
        ]
      },
      "bridgeSampleAt": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      },
      "node": {
        "anyOf": [
          {
            "$ref": "#/$defs/BridgeMetrics"
          },
          {
            "type": "null"
          }
        ]
      },
      "accounts": {
        "anyOf": [
          {
            "type": "object",
            "additionalProperties": false,
            "required": [
              "online",
              "offline",
              "connecting",
              "unknown",
              "longestObservedOnlineMs"
            ],
            "properties": {
              "online": {
                "type": "integer",
                "minimum": 0
              },
              "offline": {
                "type": "integer",
                "minimum": 0
              },
              "connecting": {
                "type": "integer",
                "minimum": 0
              },
              "unknown": {
                "type": "integer",
                "minimum": 0
              },
              "longestObservedOnlineMs": {
                "type": [
                  "integer",
                  "null"
                ],
                "minimum": 0
              }
            }
          },
          {
            "type": "null"
          }
        ]
      },
      "plugins": {
        "anyOf": [
          {
            "type": "object",
            "additionalProperties": false,
            "required": [
              "loaded",
              "failed",
              "unknown"
            ],
            "properties": {
              "loaded": {
                "type": "integer",
                "minimum": 0
              },
              "failed": {
                "type": "integer",
                "minimum": 0
              },
              "unknown": {
                "type": "integer",
                "minimum": 0
              }
            }
          },
          {
            "type": "null"
          }
        ]
      },
      "ready": {
        "type": [
          "boolean",
          "null"
        ]
      },
      "projectAvailableBytes": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      },
      "redisMemoryBytes": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      }
    }
  },
  "BridgeMetrics": {
    "type": "object",
    "additionalProperties": false,
    "description": "Metrics cover the reporting Node process only. CPU is cumulative process.cpuUsage microseconds, not percent. Event-loop delay is the latest sample mean. Null metrics means advanced monitoring was disabled.",
    "required": [
      "uptimeSeconds",
      "rssBytes",
      "heapUsedBytes",
      "heapTotalBytes",
      "cpuUserMicros",
      "cpuSystemMicros",
      "eventLoopDelayMs"
    ],
    "properties": {
      "uptimeSeconds": {
        "type": "number",
        "minimum": 0
      },
      "rssBytes": {
        "type": "integer",
        "minimum": 0
      },
      "heapUsedBytes": {
        "type": "integer",
        "minimum": 0
      },
      "heapTotalBytes": {
        "type": "integer",
        "minimum": 0
      },
      "cpuUserMicros": {
        "type": "integer",
        "minimum": 0
      },
      "cpuSystemMicros": {
        "type": "integer",
        "minimum": 0
      },
      "eventLoopDelayMs": {
        "type": [
          "number",
          "null"
        ],
        "minimum": 0
      }
    }
  },
  "ResourceRollup": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "seq",
      "startAt",
      "endAt",
      "samples",
      "completeSamples",
      "residentSamples",
      "residentBytesAverage",
      "residentBytesMax",
      "cpuSamples",
      "cpuCoresAverage",
      "cpuCoresMax"
    ],
    "properties": {
      "seq": {
        "type": "integer",
        "minimum": 1
      },
      "startAt": {
        "type": "integer",
        "minimum": 0
      },
      "endAt": {
        "type": "integer",
        "minimum": 0
      },
      "samples": {
        "type": "integer",
        "minimum": 1
      },
      "completeSamples": {
        "type": "integer",
        "minimum": 0
      },
      "residentSamples": {
        "type": "integer",
        "minimum": 0
      },
      "residentBytesAverage": {
        "type": [
          "number",
          "null"
        ],
        "minimum": 0
      },
      "residentBytesMax": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      },
      "cpuSamples": {
        "type": "integer",
        "minimum": 0
      },
      "cpuCoresAverage": {
        "type": [
          "number",
          "null"
        ],
        "minimum": 0
      },
      "cpuCoresMax": {
        "type": [
          "number",
          "null"
        ],
        "minimum": 0
      }
    }
  },
  "ResourceHistoryPage": {
    "oneOf": [
      {
        "$ref": "#/$defs/RawResourceHistoryPage"
      },
      {
        "$ref": "#/$defs/HourlyResourceHistoryPage"
      }
    ]
  },
  "HourlyResourceHistoryPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore",
      "resolution",
      "sampleIntervalSeconds",
      "rawRetentionSeconds",
      "hourlyRetentionSeconds"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 100,
        "items": {
          "$ref": "#/$defs/ResourceRollup"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      },
      "resolution": {
        "const": "hourly"
      },
      "sampleIntervalSeconds": {
        "const": 30
      },
      "rawRetentionSeconds": {
        "const": 86400
      },
      "hourlyRetentionSeconds": {
        "const": 2592000
      }
    }
  },
  "RawResourceHistoryPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore",
      "resolution",
      "sampleIntervalSeconds",
      "rawRetentionSeconds",
      "hourlyRetentionSeconds"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 100,
        "items": {
          "$ref": "#/$defs/ResourceSample"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      },
      "resolution": {
        "const": "raw"
      },
      "sampleIntervalSeconds": {
        "const": 30
      },
      "rawRetentionSeconds": {
        "const": 86400
      },
      "hourlyRetentionSeconds": {
        "const": 2592000
      }
    }
  },
  "RunHistoryPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 100,
        "items": {
          "$ref": "#/$defs/RunHistoryEntry"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      }
    }
  },
  "RunHistoryEntry": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "seq",
      "timestamp",
      "type",
      "classification",
      "taskId",
      "sessionId",
      "reason",
      "exitCode",
      "restartAt"
    ],
    "properties": {
      "seq": {
        "type": "integer",
        "minimum": 1
      },
      "timestamp": {
        "type": "integer",
        "minimum": 0
      },
      "type": {
        "enum": [
          "instance.started",
          "instance.stopped",
          "instance.exited",
          "instance.startFailed",
          "instance.ownerInterrupted"
        ]
      },
      "classification": {
        "enum": [
          "started",
          "automatic_recovery",
          "scheduled_restart_started",
          "manual_restart_started",
          "start_failed",
          "unknown_exit",
          "unknown_cleanup",
          "scheduled_restart_stop",
          "manual_restart_stop",
          "framework_restart_intent",
          "framework_shutdown_intent",
          "manual_stop",
          "owner_stop",
          "abnormal_exit"
        ]
      },
      "taskId": {
        "type": [
          "string",
          "null"
        ],
        "pattern": "^[a-f0-9]{32}$"
      },
      "sessionId": {
        "type": [
          "string",
          "null"
        ],
        "pattern": "^[a-f0-9]{32}$"
      },
      "reason": {
        "type": [
          "string",
          "null"
        ]
      },
      "exitCode": {
        "type": [
          "integer",
          "null"
        ]
      },
      "restartAt": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      }
    }
  },
  "ScheduleRecurrence": {
    "oneOf": [
      {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "kind",
          "intervalSeconds"
        ],
        "properties": {
          "kind": {
            "const": "interval"
          },
          "intervalSeconds": {
            "type": "integer",
            "minimum": 300,
            "maximum": 604800
          }
        }
      },
      {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "kind",
          "hour",
          "minute",
          "utcOffsetMinutes"
        ],
        "properties": {
          "kind": {
            "const": "daily"
          },
          "hour": {
            "type": "integer",
            "minimum": 0,
            "maximum": 23
          },
          "minute": {
            "type": "integer",
            "minimum": 0,
            "maximum": 59
          },
          "utcOffsetMinutes": {
            "type": "integer",
            "minimum": -840,
            "maximum": 840
          }
        }
      }
    ]
  },
  "ScheduleInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "confirmed",
      "action",
      "recurrence",
      "missedPolicy",
      "enabled"
    ],
    "properties": {
      "confirmed": {
        "const": true
      },
      "revision": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 1
      },
      "action": {
        "enum": [
          "restart",
          "sqlite_backup"
        ]
      },
      "sqlitePath": {
        "anyOf": [
          {
            "$ref": "#/$defs/SqliteDatabasePath"
          },
          {
            "type": "null"
          }
        ]
      },
      "confirmedSensitive": {
        "type": "boolean"
      },
      "recurrence": {
        "$ref": "#/$defs/ScheduleRecurrence"
      },
      "missedPolicy": {
        "enum": [
          "skip",
          "run_once"
        ]
      },
      "enabled": {
        "type": "boolean"
      }
    },
    "if": {
      "properties": {
        "action": {
          "const": "sqlite_backup"
        }
      }
    },
    "then": {
      "required": [
        "sqlitePath",
        "confirmedSensitive"
      ],
      "properties": {
        "sqlitePath": {
          "$ref": "#/$defs/SqliteDatabasePath"
        },
        "confirmedSensitive": {
          "const": true
        }
      }
    },
    "else": {
      "properties": {
        "sqlitePath": {
          "type": "null"
        },
        "confirmedSensitive": {
          "const": false
        }
      }
    }
  },
  "SqliteDatabasePath": {
    "type": "string",
    "pattern": "^data/db/[^/]+(?:/[^/]+){0,4}$",
    "maxLength": 256,
    "description": "Instance-relative. Core additionally enforces UTF-8 byte limit, safe components, sensitive name exclusions and root identity."
  },
  "InstanceSchedule": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "index",
      "instanceId",
      "action",
      "sqlitePath",
      "recurrence",
      "missedPolicy",
      "enabled",
      "revision",
      "nextRunAt",
      "createdAt",
      "updatedAt"
    ],
    "properties": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "index": {
        "type": "integer",
        "minimum": 1
      },
      "instanceId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "action": {
        "enum": [
          "restart",
          "sqlite_backup"
        ]
      },
      "sqlitePath": {
        "anyOf": [
          {
            "$ref": "#/$defs/SqliteDatabasePath"
          },
          {
            "type": "null"
          }
        ]
      },
      "recurrence": {
        "$ref": "#/$defs/ScheduleRecurrence"
      },
      "missedPolicy": {
        "enum": [
          "skip",
          "run_once"
        ]
      },
      "enabled": {
        "type": "boolean"
      },
      "revision": {
        "type": "integer",
        "minimum": 1
      },
      "nextRunAt": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      },
      "createdAt": {
        "type": "integer",
        "minimum": 0
      },
      "updatedAt": {
        "type": "integer",
        "minimum": 0
      }
    }
  },
  "SchedulePage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 100,
        "items": {
          "$ref": "#/$defs/InstanceSchedule"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      }
    }
  },
  "ScheduleRun": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "seq",
      "id",
      "scheduleId",
      "revision",
      "scheduledFor",
      "observedAt",
      "missedOccurrences",
      "state",
      "taskId",
      "skipReason",
      "errorCode",
      "dispatchedAt",
      "finishedAt"
    ],
    "properties": {
      "seq": {
        "type": "integer",
        "minimum": 1
      },
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "scheduleId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "revision": {
        "type": "integer",
        "minimum": 1
      },
      "scheduledFor": {
        "type": "integer",
        "minimum": 0
      },
      "observedAt": {
        "type": "integer",
        "minimum": 0
      },
      "missedOccurrences": {
        "type": "integer",
        "minimum": 0
      },
      "state": {
        "enum": [
          "pending",
          "running",
          "paused",
          "cancel_requested",
          "succeeded",
          "failed",
          "cancelled",
          "interrupted",
          "skipped"
        ]
      },
      "taskId": {
        "type": [
          "string",
          "null"
        ],
        "pattern": "^[a-f0-9]{32}$"
      },
      "skipReason": {
        "enum": [
          "missed_window",
          "catch_up_expired",
          "instance_busy",
          "instance_not_owned_running",
          "instance_forgotten",
          "platform_unsupported",
          "task_queue_full",
          null
        ]
      },
      "errorCode": {
        "type": [
          "string",
          "null"
        ]
      },
      "dispatchedAt": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      },
      "finishedAt": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      }
    }
  },
  "ScheduleRunPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 100,
        "items": {
          "$ref": "#/$defs/ScheduleRun"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      }
    }
  },
  "SqliteSensitiveApproval": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "confirmedSensitive"
    ],
    "properties": {
      "confirmedSensitive": {
        "const": true
      }
    }
  },
  "SqliteTarget": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "confirmedSensitive"
    ],
    "properties": {
      "path": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "confirmedSensitive": {
        "const": true
      }
    }
  },
  "SqliteDatabaseScan": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "limited"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 256,
        "items": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "path",
            "bytes",
            "journalMode"
          ],
          "properties": {
            "path": {
              "$ref": "#/$defs/SqliteDatabasePath"
            },
            "bytes": {
              "type": "integer",
              "minimum": 0,
              "maximum": 67108864
            },
            "journalMode": {
              "enum": [
                "wal",
                "rollback"
              ]
            }
          }
        }
      },
      "limited": {
        "type": "boolean"
      }
    }
  },
  "SqliteSchema": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "tables",
      "limited"
    ],
    "properties": {
      "path": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "limited": {
        "type": "boolean"
      },
      "tables": {
        "type": "array",
        "maxItems": 24,
        "items": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "name",
            "columns",
            "indexes"
          ],
          "properties": {
            "name": {
              "type": "string",
              "minLength": 1,
              "maxLength": 128
            },
            "columns": {
              "type": "array",
              "maxItems": 32,
              "items": {
                "type": "object",
                "additionalProperties": false,
                "required": [
                  "name",
                  "declaredType",
                  "notNull",
                  "primaryKeyPosition"
                ],
                "properties": {
                  "name": {
                    "type": "string",
                    "minLength": 1,
                    "maxLength": 128
                  },
                  "declaredType": {
                    "type": "string",
                    "maxLength": 128
                  },
                  "notNull": {
                    "type": "boolean"
                  },
                  "primaryKeyPosition": {
                    "type": "integer",
                    "minimum": 0
                  }
                }
              }
            },
            "indexes": {
              "type": "array",
              "maxItems": 16,
              "items": {
                "type": "object",
                "additionalProperties": false,
                "required": [
                  "name",
                  "unique",
                  "partial",
                  "columns"
                ],
                "properties": {
                  "name": {
                    "type": "string",
                    "minLength": 1,
                    "maxLength": 128
                  },
                  "unique": {
                    "type": "boolean"
                  },
                  "partial": {
                    "type": "boolean"
                  },
                  "columns": {
                    "type": "array",
                    "maxItems": 32,
                    "items": {
                      "anyOf": [
                        {
                          "type": "string",
                          "maxLength": 128
                        },
                        {
                          "type": "null"
                        }
                      ]
                    }
                  }
                }
              }
            }
          }
        }
      }
    }
  },
  "SqliteQueryInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "table",
      "limit",
      "offset",
      "confirmedSensitive"
    ],
    "properties": {
      "path": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "table": {
        "type": "string",
        "minLength": 1,
        "maxLength": 128
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100
      },
      "offset": {
        "type": "integer",
        "minimum": 0,
        "maximum": 10000
      },
      "confirmedSensitive": {
        "const": true
      }
    }
  },
  "SqliteCell": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "kind",
      "value",
      "truncated"
    ],
    "properties": {
      "kind": {
        "enum": [
          "null",
          "integer",
          "real",
          "text",
          "text_bytes",
          "blob"
        ]
      },
      "value": {
        "anyOf": [
          {
            "type": "string",
            "maxLength": 1024
          },
          {
            "type": "null"
          }
        ]
      },
      "truncated": {
        "type": "boolean"
      }
    }
  },
  "SqliteOffset": {
    "anyOf": [
      {
        "type": "integer",
        "minimum": 0,
        "maximum": 10000
      },
      {
        "type": "null"
      }
    ]
  },
  "SqliteDataPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "table",
      "columns",
      "rows",
      "nextOffset"
    ],
    "properties": {
      "path": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "table": {
        "type": "string",
        "minLength": 1,
        "maxLength": 128
      },
      "columns": {
        "type": "array",
        "maxItems": 32,
        "items": {
          "type": "string",
          "minLength": 1,
          "maxLength": 128
        }
      },
      "rows": {
        "type": "array",
        "maxItems": 100,
        "items": {
          "type": "array",
          "maxItems": 32,
          "items": {
            "$ref": "#/$defs/SqliteCell"
          }
        }
      },
      "nextOffset": {
        "$ref": "#/$defs/SqliteOffset"
      }
    }
  },
  "SqliteExportInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "table",
      "limit",
      "offset",
      "confirmedSensitive",
      "format"
    ],
    "properties": {
      "path": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "table": {
        "type": "string",
        "minLength": 1,
        "maxLength": 128
      },
      "limit": {
        "type": "integer",
        "minimum": 1,
        "maximum": 100
      },
      "offset": {
        "type": "integer",
        "minimum": 0,
        "maximum": 10000
      },
      "confirmedSensitive": {
        "const": true
      },
      "format": {
        "enum": [
          "csv",
          "json"
        ]
      }
    }
  },
  "SqliteExportPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "format",
      "content",
      "rows",
      "nextOffset"
    ],
    "properties": {
      "format": {
        "enum": [
          "csv",
          "json"
        ]
      },
      "content": {
        "type": "string",
        "maxLength": 262144
      },
      "rows": {
        "type": "integer",
        "minimum": 0,
        "maximum": 100
      },
      "nextOffset": {
        "$ref": "#/$defs/SqliteOffset"
      }
    }
  },
  "SqliteBackupManifest": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "formatVersion",
      "backupId",
      "sourcePath",
      "createdAt",
      "bytes",
      "sha256",
      "consistency",
      "artifact"
    ],
    "properties": {
      "formatVersion": {
        "const": 1
      },
      "backupId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "sourcePath": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "createdAt": {
        "type": "integer",
        "minimum": 0
      },
      "bytes": {
        "type": "integer",
        "minimum": 1,
        "maximum": 67108864
      },
      "sha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "consistency": {
        "const": "sqlite_online_backup"
      },
      "artifact": {
        "const": "sqlite"
      }
    }
  },
  "SqliteBackupInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "confirmed",
      "confirmedSensitive"
    ],
    "properties": {
      "path": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "confirmed": {
        "const": true
      },
      "confirmedSensitive": {
        "const": true
      }
    }
  },
  "SqliteBackupList": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 128,
        "items": {
          "$ref": "#/$defs/SqliteBackupManifest"
        }
      }
    }
  },
  "SqliteRestoreTarget": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "backupId",
      "targetPath",
      "confirmedSensitive"
    ],
    "properties": {
      "backupId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "targetPath": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "confirmedSensitive": {
        "const": true
      }
    }
  },
  "SqliteRestoreInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "backupId",
      "targetPath",
      "revision",
      "confirmed",
      "confirmedSensitive"
    ],
    "properties": {
      "backupId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "targetPath": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "revision": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "confirmed": {
        "const": true
      },
      "confirmedSensitive": {
        "const": true
      }
    }
  },
  "SqliteRestorePreview": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "backupId",
      "targetPath",
      "sha256",
      "bytes",
      "revision",
      "conflict",
      "requiresStopped"
    ],
    "properties": {
      "backupId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "targetPath": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "sha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "bytes": {
        "type": "integer",
        "minimum": 1,
        "maximum": 67108864
      },
      "revision": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "conflict": {
        "enum": [
          "none",
          "occupied"
        ]
      },
      "requiresStopped": {
        "const": true
      }
    }
  },
  "SqliteRestoreReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "backupId",
      "targetPath",
      "sha256",
      "bytes",
      "created"
    ],
    "properties": {
      "backupId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "targetPath": {
        "$ref": "#/$defs/SqliteDatabasePath"
      },
      "sha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "bytes": {
        "type": "integer",
        "minimum": 1,
        "maximum": 67108864
      },
      "created": {
        "const": true
      }
    }
  },
  "InstanceSnapshotInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "confirmed",
      "confirmedSensitive",
      "confirmedOffline"
    ],
    "properties": {
      "confirmed": {
        "const": true
      },
      "confirmedSensitive": {
        "const": true
      },
      "confirmedOffline": {
        "const": true
      }
    }
  },
  "InstanceSnapshotReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "backupId",
      "sha256",
      "bytes",
      "entries",
      "redisIncluded",
      "createdAt"
    ],
    "properties": {
      "backupId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "sha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "bytes": {
        "type": "integer",
        "minimum": 0,
        "maximum": 8589934592
      },
      "entries": {
        "type": "integer",
        "minimum": 0,
        "maximum": 32768
      },
      "redisIncluded": {
        "type": "boolean"
      },
      "createdAt": {
        "type": "integer",
        "minimum": 0
      }
    }
  },
  "InstanceSnapshotList": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 16,
        "items": {
          "$ref": "#/$defs/InstanceSnapshotReceipt"
        }
      }
    }
  },
  "InstanceSnapshotRestoreInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "backupId",
      "sha256",
      "name",
      "confirmed",
      "confirmedSensitive"
    ],
    "properties": {
      "backupId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "sha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "name": {
        "type": "string",
        "minLength": 1,
        "maxLength": 128
      },
      "confirmed": {
        "const": true
      },
      "confirmedSensitive": {
        "const": true
      }
    }
  },
  "InstanceSnapshotRestoreReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "backupId",
      "instanceId",
      "projectPath",
      "redisRestored",
      "dependenciesRequireReview"
    ],
    "properties": {
      "backupId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "instanceId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "projectPath": {
        "type": "string",
        "minLength": 1
      },
      "redisRestored": {
        "type": "boolean"
      },
      "dependenciesRequireReview": {
        "const": true
      }
    }
  },
  "MigrationTarget": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "hostId",
      "target",
      "formatVersion"
    ],
    "properties": {
      "hostId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "target": {
        "const": "x86_64-pc-windows-msvc"
      },
      "formatVersion": {
        "const": 1
      }
    }
  },
  "MigrationExportInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "targetHostId",
      "confirmed",
      "confirmedSensitive",
      "confirmedOffline"
    ],
    "properties": {
      "targetHostId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "confirmed": {
        "const": true
      },
      "confirmedSensitive": {
        "const": true
      },
      "confirmedOffline": {
        "const": true
      }
    }
  },
  "MigrationTicket": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "migrationId",
      "targetHostId",
      "sha256",
      "handoffCode"
    ],
    "properties": {
      "migrationId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "targetHostId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "sha256": {
        "$ref": "#/$defs/Sha256"
      },
      "handoffCode": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    }
  },
  "MigrationImportInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "migrationId",
      "sha256",
      "handoffCode",
      "reviewOnly",
      "confirmed",
      "confirmedSensitive"
    ],
    "properties": {
      "migrationId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "sha256": {
        "$ref": "#/$defs/Sha256"
      },
      "handoffCode": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "reviewOnly": {
        "type": "boolean"
      },
      "confirmed": {
        "const": true
      },
      "confirmedSensitive": {
        "const": true
      }
    }
  },
  "MigrationActivateInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "sha256",
      "confirmed",
      "confirmedPathsAndDependencies"
    ],
    "properties": {
      "sha256": {
        "$ref": "#/$defs/Sha256"
      },
      "confirmed": {
        "const": true
      },
      "confirmedPathsAndDependencies": {
        "const": true
      }
    }
  },
  "MigrationActivated": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "instanceId",
      "migrationId",
      "startAllowed"
    ],
    "properties": {
      "instanceId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "migrationId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "startAllowed": {
        "const": true
      }
    }
  },
  "MigrationReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "migrationId",
      "phase",
      "sha256",
      "bytes",
      "entries",
      "sourceTarget",
      "targetHostId",
      "framework",
      "redisVersion",
      "dependenciesRequireReview",
      "pathAndPortReviewRequired"
    ],
    "properties": {
      "migrationId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "instanceId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "phase": {
        "enum": [
          "exported",
          "preview",
          "held"
        ]
      },
      "sha256": {
        "$ref": "#/$defs/Sha256"
      },
      "bytes": {
        "type": "integer",
        "minimum": 0,
        "maximum": 8589934592
      },
      "entries": {
        "type": "integer",
        "minimum": 1,
        "maximum": 32768
      },
      "sourceTarget": {
        "const": "x86_64-pc-windows-msvc"
      },
      "targetHostId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "framework": {
        "enum": [
          "miao",
          "trss"
        ]
      },
      "redisVersion": {
        "type": [
          "string",
          "null"
        ]
      },
      "dependenciesRequireReview": {
        "const": true
      },
      "pathAndPortReviewRequired": {
        "const": true
      }
    }
  },
  "FrameworkConfigProfile": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "framework",
      "adapterSha256",
      "editMode",
      "fields"
    ],
    "properties": {
      "framework": {
        "enum": [
          "trss",
          "miao"
        ]
      },
      "adapterSha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "editMode": {
        "const": "text"
      },
      "fields": {
        "type": "array",
        "maxItems": 32,
        "items": {
          "$ref": "#/$defs/FrameworkConfigField"
        }
      }
    }
  },
  "InstanceBridge": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "configuration",
      "runtime",
      "listenerAvailable",
      "bundledVersion",
      "bundledSha256",
      "lastErrorCode",
      "accountAdapters"
    ],
    "properties": {
      "configuration": {
        "$ref": "#/$defs/BridgeConfiguration"
      },
      "runtime": {
        "anyOf": [
          {
            "$ref": "#/$defs/BridgeStatus"
          },
          {
            "type": "null"
          }
        ]
      },
      "listenerAvailable": {
        "type": "boolean"
      },
      "bundledVersion": {
        "type": "string"
      },
      "bundledSha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "lastErrorCode": {
        "type": [
          "string",
          "null"
        ]
      },
      "accountAdapters": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/BridgeAdapter"
        }
      }
    }
  },
  "BridgeAdapter": {
    "type": "object",
    "additionalProperties": false,
    "description": "Reviewed source and capability registry, not a claim that the optional adapter is installed or connected. Current account observations are separate.",
    "required": [
      "id",
      "framework",
      "name",
      "source",
      "installation",
      "connection",
      "configuration",
      "operations",
      "redistributionAllowed"
    ],
    "properties": {
      "id": {
        "type": "string"
      },
      "framework": {
        "enum": [
          "trss",
          "miao"
        ]
      },
      "name": {
        "type": "string"
      },
      "source": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "repository",
          "commit",
          "path",
          "licenseEvidence"
        ],
        "properties": {
          "repository": {
            "type": "string"
          },
          "commit": {
            "type": "string",
            "pattern": "^[a-f0-9]{40}$"
          },
          "path": {
            "type": "string"
          },
          "licenseEvidence": {
            "type": "string"
          }
        }
      },
      "installation": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "type",
          "runtimeIndicator"
        ],
        "properties": {
          "type": {
            "enum": [
              "framework_bundled",
              "optional_upstream_plugin"
            ]
          },
          "runtimeIndicator": {
            "type": "string"
          }
        }
      },
      "connection": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "source",
          "unobservableState"
        ],
        "properties": {
          "source": {
            "type": "string"
          },
          "unobservableState": {
            "const": "unknown"
          }
        }
      },
      "configuration": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "status",
          "schema",
          "reason"
        ],
        "properties": {
          "status": {
            "enum": [
              "external",
              "unsupported",
              "read_only"
            ]
          },
          "schema": {
            "anyOf": [
              {
                "$ref": "#/$defs/JsonValue"
              },
              {
                "type": "null"
              }
            ]
          },
          "reason": {
            "type": "string"
          }
        }
      },
      "operations": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "observe",
          "login",
          "scan",
          "verify",
          "configureSigning",
          "logout",
          "reconnect"
        ],
        "properties": {
          "observe": {
            "enum": [
              "available",
              "unsupported"
            ]
          },
          "login": {
            "const": "unsupported"
          },
          "scan": {
            "const": "unsupported"
          },
          "verify": {
            "const": "unsupported"
          },
          "configureSigning": {
            "const": "unsupported"
          },
          "logout": {
            "const": "unsupported"
          },
          "reconnect": {
            "const": "unsupported"
          }
        }
      },
      "redistributionAllowed": {
        "const": false
      }
    }
  },
  "BridgeStatus": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "state",
      "sessionId",
      "runtimeId",
      "connectedAt",
      "lastSeenAt",
      "lastSnapshotAt",
      "seq",
      "revision",
      "fresh",
      "reason",
      "capabilities",
      "snapshot",
      "accountsObservedSince"
    ],
    "properties": {
      "state": {
        "enum": [
          "connecting",
          "ready",
          "stale",
          "revoked",
          "incompatible"
        ]
      },
      "sessionId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "runtimeId": {
        "type": [
          "string",
          "null"
        ]
      },
      "connectedAt": {
        "type": [
          "integer",
          "null"
        ]
      },
      "lastSeenAt": {
        "type": [
          "integer",
          "null"
        ]
      },
      "lastSnapshotAt": {
        "type": [
          "integer",
          "null"
        ]
      },
      "seq": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      },
      "revision": {
        "type": "integer",
        "minimum": 0
      },
      "fresh": {
        "type": "boolean"
      },
      "reason": {
        "type": [
          "string",
          "null"
        ]
      },
      "capabilities": {
        "type": "array",
        "maxItems": 5,
        "uniqueItems": true,
        "items": {
          "enum": [
            "runtime.snapshot",
            "runtime.lifecycle",
            "accounts.observe",
            "accounts.challenge",
            "guoba.config"
          ]
        }
      },
      "snapshot": {
        "anyOf": [
          {
            "$ref": "#/$defs/BridgeRuntimeSnapshot"
          },
          {
            "type": "null"
          }
        ]
      },
      "accountsObservedSince": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/BridgeAccountObservation"
        }
      }
    }
  },
  "BridgeAccountObservation": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "adapter",
      "accountId",
      "observedSince"
    ],
    "properties": {
      "adapter": {
        "type": "string"
      },
      "accountId": {
        "type": "string"
      },
      "observedSince": {
        "type": "integer"
      }
    }
  },
  "BridgeRuntimeSnapshot": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "ready",
      "plugins",
      "redis",
      "metrics",
      "accounts"
    ],
    "properties": {
      "ready": {
        "type": [
          "boolean",
          "null"
        ]
      },
      "plugins": {
        "type": "array",
        "maxItems": 256,
        "items": {
          "$ref": "#/$defs/BridgePlugin"
        }
      },
      "redis": {
        "enum": [
          "connected",
          "disconnected",
          "unknown"
        ]
      },
      "metrics": {
        "anyOf": [
          {
            "$ref": "#/$defs/BridgeMetrics"
          },
          {
            "type": "null"
          }
        ]
      },
      "accounts": {
        "type": "array",
        "maxItems": 256,
        "items": {
          "$ref": "#/$defs/BridgeAccount"
        }
      }
    }
  },
  "BridgeAccount": {
    "type": "object",
    "additionalProperties": false,
    "description": "Identity is the tuple (instanceId,adapter,accountId). Never key accounts only by display name. No secret or private message fields are permitted.",
    "required": [
      "adapter",
      "accountId",
      "state",
      "nickname",
      "avatarUrl",
      "onlineSince"
    ],
    "properties": {
      "adapter": {
        "type": "string",
        "minLength": 1,
        "maxLength": 128
      },
      "accountId": {
        "type": "string",
        "minLength": 1,
        "maxLength": 128
      },
      "state": {
        "enum": [
          "online",
          "offline",
          "connecting",
          "unknown"
        ]
      },
      "nickname": {
        "type": [
          "string",
          "null"
        ],
        "maxLength": 256
      },
      "avatarUrl": {
        "type": [
          "string",
          "null"
        ],
        "maxLength": 2048
      },
      "onlineSince": {
        "type": [
          "integer",
          "null"
        ],
        "description": "Only supplied when the upstream exposes the real timestamp; observation start is separate."
      }
    }
  },
  "BridgePlugin": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "name",
      "status"
    ],
    "properties": {
      "name": {
        "type": "string",
        "minLength": 1,
        "maxLength": 128
      },
      "status": {
        "enum": [
          "loaded",
          "failed",
          "unknown"
        ]
      }
    }
  },
  "BridgeNotice": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "revision",
      "timestamp",
      "sessionId",
      "runtimeId",
      "kind",
      "seq",
      "reason"
    ],
    "properties": {
      "revision": {
        "type": "integer",
        "minimum": 0
      },
      "timestamp": {
        "type": "integer"
      },
      "sessionId": {
        "type": "string"
      },
      "runtimeId": {
        "type": [
          "string",
          "null"
        ]
      },
      "kind": {
        "type": "string"
      },
      "seq": {
        "type": [
          "integer",
          "null"
        ]
      },
      "reason": {
        "type": [
          "string",
          "null"
        ]
      }
    }
  },
  "BridgeHistoryEntry": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "seq",
      "instanceId",
      "sessionId",
      "timestamp",
      "kind",
      "data"
    ],
    "properties": {
      "seq": {
        "type": "integer",
        "minimum": 0
      },
      "instanceId": {
        "type": "string"
      },
      "sessionId": {
        "type": "string"
      },
      "timestamp": {
        "type": "integer"
      },
      "kind": {
        "type": "string"
      },
      "data": {
        "oneOf": [
          {
            "$ref": "#/$defs/BridgeNotice"
          },
          {
            "$ref": "#/$defs/BridgeAccountHistory"
          }
        ]
      }
    }
  },
  "BridgeAccountHistory": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "accounts",
      "observedSince",
      "fresh"
    ],
    "properties": {
      "accounts": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/BridgeAccount"
        }
      },
      "observedSince": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/BridgeAccountObservation"
        }
      },
      "fresh": {
        "type": "boolean"
      }
    }
  },
  "BridgeHistoryPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 100,
        "items": {
          "$ref": "#/$defs/BridgeHistoryEntry"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      }
    }
  },
  "Capability": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "status"
    ],
    "properties": {
      "id": {
        "type": "string",
        "minLength": 1
      },
      "status": {
        "enum": [
          "available",
          "planned",
          "unsupported"
        ]
      },
      "reason": {
        "type": "string",
        "minLength": 1
      }
    },
    "allOf": [
      {
        "if": {
          "properties": {
            "status": {
              "enum": [
                "planned",
                "unsupported"
              ]
            }
          },
          "required": [
            "status"
          ]
        },
        "then": {
          "required": [
            "reason"
          ],
          "properties": {
            "reason": {
              "type": "string"
            }
          }
        }
      }
    ]
  },
  "Capabilities": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items"
    ],
    "properties": {
      "frameworkRequirements": {
        "type": "array",
        "maxItems": 16,
        "description": "Reviewed installation tools from the owner's pinned framework definitions. Optional for older owners. Metadata never grants execution capabilities.",
        "items": {
          "$ref": "#/$defs/FrameworkRequirement"
        }
      },
      "items": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/Capability"
        }
      }
    }
  },
  "FrameworkRequirement": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "framework",
      "name",
      "repository",
      "commit",
      "nodeVersion",
      "pnpmVersion",
      "nativeAddonRequired"
    ],
    "properties": {
      "framework": {
        "enum": [
          "miao",
          "trss"
        ]
      },
      "name": {
        "type": "string",
        "minLength": 1,
        "maxLength": 128
      },
      "repository": {
        "type": "string",
        "pattern": "^https://",
        "maxLength": 512
      },
      "commit": {
        "type": "string",
        "pattern": "^[a-f0-9]{40}$"
      },
      "nodeVersion": {
        "type": "string",
        "pattern": "^[0-9]+\\.[0-9]+\\.[0-9]+$"
      },
      "pnpmVersion": {
        "type": "string",
        "pattern": "^[0-9]+\\.[0-9]+\\.[0-9]+$"
      },
      "nativeAddonRequired": {
        "type": "boolean"
      }
    }
  },
  "SetupRequest": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "token",
      "password"
    ],
    "properties": {
      "token": {
        "type": "string",
        "minLength": 1
      },
      "password": {
        "type": "string",
        "minLength": 12,
        "maxLength": 256,
        "description": "At least 12 Unicode code points and at most 256 UTF-8 bytes. JSON Schema maxLength counts code points; the server and development Mock separately enforce the UTF-8 byte limit."
      }
    }
  },
  "LoginRequest": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "password"
    ],
    "properties": {
      "password": {
        "type": "string",
        "maxLength": 256,
        "description": "At most 256 UTF-8 bytes, separately enforced by the server and development Mock because JSON Schema maxLength counts code points. No minimum is applied to login; the server still verifies the supplied password."
      },
      "username": {
        "anyOf": [
          {
            "const": "admin"
          },
          {
            "$ref": "#/$defs/RemoteUsername"
          },
          {
            "type": "null"
          }
        ]
      },
      "readOnly": {
        "type": "boolean",
        "default": false
      }
    }
  },
  "RemoteUsername": {
    "type": "string",
    "pattern": "^(?!admin$)[a-z0-9_-]{3,48}$"
  },
  "Session": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "csrfToken",
      "expiresAt",
      "role"
    ],
    "properties": {
      "csrfToken": {
        "type": "string",
        "minLength": 1
      },
      "expiresAt": {
        "type": "integer",
        "minimum": 0
      },
      "role": {
        "$ref": "#/$defs/RemoteRole"
      }
    }
  },
  "RemoteRole": {
    "enum": [
      "admin",
      "operator",
      "viewer"
    ]
  },
  "RemoteHostId": {
    "type": "string",
    "pattern": "^[a-f0-9]{32}$"
  },
  "RemoteHost": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "hostId",
      "protocolVersion",
      "version",
      "role",
      "capabilities"
    ],
    "properties": {
      "hostId": {
        "$ref": "#/$defs/RemoteHostId"
      },
      "protocolVersion": {
        "const": 1
      },
      "version": {
        "type": "string",
        "minLength": 1
      },
      "role": {
        "$ref": "#/$defs/RemoteRole"
      },
      "capabilities": {
        "type": "array",
        "maxItems": 64,
        "items": {
          "$ref": "#/$defs/Capability"
        }
      }
    }
  },
  "RemoteInstance": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "index",
      "name",
      "framework",
      "desiredState",
      "observedState",
      "bridgeConnectivity",
      "createdAt"
    ],
    "properties": {
      "id": {
        "$ref": "#/$defs/RemoteHostId"
      },
      "index": {
        "type": "integer",
        "minimum": 1
      },
      "name": {
        "type": "string",
        "minLength": 1,
        "maxLength": 120
      },
      "framework": {
        "type": "string",
        "minLength": 1,
        "maxLength": 64
      },
      "desiredState": {
        "enum": [
          "stopped",
          "running"
        ]
      },
      "observedState": {
        "enum": [
          "unknown",
          "starting",
          "running",
          "stopping",
          "stopped",
          "failed",
          "backoff"
        ]
      },
      "bridgeConnectivity": {
        "enum": [
          "unavailable",
          "connecting",
          "ready",
          "stale",
          "incompatible"
        ]
      },
      "createdAt": {
        "type": "integer",
        "minimum": 0
      }
    }
  },
  "RemoteSnapshot": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "hostId",
      "items",
      "cursor"
    ],
    "properties": {
      "hostId": {
        "$ref": "#/$defs/RemoteHostId"
      },
      "items": {
        "type": "array",
        "maxItems": 256,
        "items": {
          "$ref": "#/$defs/RemoteInstance"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0,
        "maximum": 9007199254740991
      }
    }
  },
  "RemoteEvent": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "seq",
      "timestamp",
      "type",
      "hostId",
      "instanceId",
      "taskId",
      "data"
    ],
    "properties": {
      "seq": {
        "type": "integer",
        "minimum": 1,
        "maximum": 9007199254740991
      },
      "timestamp": {
        "type": "integer",
        "minimum": 0
      },
      "type": {
        "enum": [
          "instance.registered",
          "instance.imported",
          "instance.forgotten",
          "instance.starting",
          "instance.started",
          "instance.startFailed",
          "instance.exited",
          "instance.stopped",
          "instance.ownerInterrupted",
          "instance.stopRequested",
          "instance.bridgeConnectivity"
        ]
      },
      "hostId": {
        "$ref": "#/$defs/RemoteHostId"
      },
      "instanceId": {
        "$ref": "#/$defs/RemoteHostId"
      },
      "taskId": {
        "type": "null"
      },
      "data": {
        "type": "object",
        "additionalProperties": false,
        "properties": {}
      }
    }
  },
  "RemoteEventPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "hostId",
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "hostId": {
        "$ref": "#/$defs/RemoteHostId"
      },
      "items": {
        "type": "array",
        "maxItems": 100,
        "items": {
          "$ref": "#/$defs/RemoteEvent"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0,
        "maximum": 9007199254740991
      },
      "hasMore": {
        "type": "boolean"
      }
    }
  },
  "RemoteStreamMessage": {
    "oneOf": [
      {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "kind",
          "event"
        ],
        "properties": {
          "kind": {
            "const": "event"
          },
          "event": {
            "$ref": "#/$defs/RemoteEvent"
          }
        }
      },
      {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "kind",
          "reason"
        ],
        "properties": {
          "kind": {
            "const": "resync"
          },
          "reason": {
            "type": "string",
            "minLength": 1
          }
        }
      }
    ]
  },
  "RemoteDirectoryInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path"
    ],
    "properties": {
      "path": {
        "$ref": "#/$defs/ProjectRelativePath"
      }
    }
  },
  "RemoteDirectory": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "hostId",
      "instanceId",
      "listing"
    ],
    "properties": {
      "hostId": {
        "$ref": "#/$defs/RemoteHostId"
      },
      "instanceId": {
        "$ref": "#/$defs/RemoteHostId"
      },
      "listing": {
        "$ref": "#/$defs/FileList"
      }
    }
  },
  "FileList": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "entries"
    ],
    "properties": {
      "entries": {
        "type": "array",
        "maxItems": 128,
        "items": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "name",
            "kind"
          ],
          "properties": {
            "name": {
              "type": "string",
              "minLength": 1
            },
            "kind": {
              "enum": [
                "file",
                "directory"
              ]
            }
          }
        }
      }
    }
  },
  "RemoteGrant": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "instanceId",
      "modules"
    ],
    "properties": {
      "instanceId": {
        "$ref": "#/$defs/RemoteHostId"
      },
      "modules": {
        "type": "array",
        "minItems": 1,
        "maxItems": 3,
        "uniqueItems": true,
        "items": {
          "enum": [
            "instances.read",
            "events.read",
            "files.list"
          ]
        }
      }
    }
  },
  "RemoteAccountCreate": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "role",
      "enabled",
      "grants",
      "password",
      "confirmed"
    ],
    "properties": {
      "role": {
        "$ref": "#/$defs/RemoteRole"
      },
      "enabled": {
        "type": "boolean"
      },
      "grants": {
        "type": "array",
        "maxItems": 64,
        "items": {
          "$ref": "#/$defs/RemoteGrant"
        }
      },
      "revision": {
        "type": "null"
      },
      "password": {
        "type": "string",
        "minLength": 12,
        "maxLength": 256
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "RemoteAccountUpdate": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "role",
      "enabled",
      "grants",
      "revision",
      "confirmed"
    ],
    "properties": {
      "role": {
        "$ref": "#/$defs/RemoteRole"
      },
      "enabled": {
        "type": "boolean"
      },
      "grants": {
        "type": "array",
        "maxItems": 64,
        "items": {
          "$ref": "#/$defs/RemoteGrant"
        }
      },
      "revision": {
        "type": "integer",
        "minimum": 1
      },
      "password": {
        "anyOf": [
          {
            "type": "string",
            "minLength": 12,
            "maxLength": 256
          },
          {
            "type": "null"
          }
        ]
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "RemoteAccount": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "username",
      "subject",
      "role",
      "enabled",
      "grants",
      "revision"
    ],
    "properties": {
      "username": {
        "$ref": "#/$defs/RemoteUsername"
      },
      "subject": {
        "$ref": "#/$defs/RemoteHostId"
      },
      "role": {
        "$ref": "#/$defs/RemoteRole"
      },
      "enabled": {
        "type": "boolean"
      },
      "grants": {
        "type": "array",
        "maxItems": 64,
        "items": {
          "$ref": "#/$defs/RemoteGrant"
        }
      },
      "revision": {
        "type": "integer",
        "minimum": 1
      }
    }
  },
  "RemoteAccountList": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 64,
        "items": {
          "$ref": "#/$defs/RemoteAccount"
        }
      }
    }
  },
  "RemoteAuditPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      },
      "items": {
        "type": "array",
        "maxItems": 100,
        "items": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "seq",
            "timestamp",
            "hostId",
            "subject",
            "instanceId",
            "action",
            "outcome",
            "requestId"
          ],
          "properties": {
            "seq": {
              "type": "integer",
              "minimum": 1
            },
            "timestamp": {
              "type": "integer",
              "minimum": 0
            },
            "hostId": {
              "$ref": "#/$defs/RemoteHostId"
            },
            "subject": {
              "anyOf": [
                {
                  "enum": [
                    "owner-admin",
                    "local-owner",
                    "unknown"
                  ]
                },
                {
                  "$ref": "#/$defs/RemoteHostId"
                }
              ]
            },
            "instanceId": {
              "anyOf": [
                {
                  "type": "null"
                },
                {
                  "$ref": "#/$defs/RemoteHostId"
                }
              ]
            },
            "action": {
              "enum": [
                "account.create",
                "account.change",
                "auth.setup",
                "auth.login",
                "auth.logout",
                "files.list"
              ]
            },
            "outcome": {
              "enum": [
                "accepted",
                "denied"
              ]
            },
            "requestId": {
              "type": "string",
              "minLength": 1
            }
          }
        }
      }
    }
  },
  "Ok": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "ok"
    ],
    "properties": {
      "ok": {
        "const": true
      }
    }
  },
  "Empty": {
    "type": "object",
    "additionalProperties": false,
    "properties": {}
  },
  "RootPreference": {
    "type": [
      "string",
      "null"
    ],
    "minLength": 1,
    "maxLength": 4096,
    "description": "Null resets the preference. Relative ordinary components resolve against the active data root; slash and backslash are normalized as separators. Absolute paths must be native to the owning host: Windows requires an explicit drive, Unix rejects drive paths. UNC/device forms, parent/current components, duplicate interior separators, control characters, <>:\"|?*, reserved device stems, trailing dots and spaces are rejected. The server also enforces at most 4096 UTF-8 bytes; JSON Schema maxLength counts code points. This schema expresses the common lexical rules and the union of native absolute forms, not cross-platform support. Saving does not inspect, create or move directories.",
    "pattern": "^(?:(?:[A-Za-z]:[\\\\/]|[\\\\/])?(?:[^<>:\"|?*\\\\/]+(?:[\\\\/][^<>:\"|?*\\\\/]+)*[\\\\/]?)?|[A-Za-z]:[\\\\/]{2})$",
    "allOf": [
      {
        "not": {
          "type": "string",
          "pattern": "[\\u0000-\\u001f\\u007f-\\u009f]"
        }
      },
      {
        "not": {
          "type": "string",
          "pattern": "[. ](?:[\\\\/]|$)"
        }
      },
      {
        "not": {
          "type": "string",
          "pattern": "(?:^|[\\\\/])(?:[Cc][Oo][Nn]|[Pp][Rr][Nn]|[Aa][Uu][Xx]|[Nn][Uu][Ll]|[Cc][Oo][Mm][1-9]|[Ll][Pp][Tt][1-9])(?:\\.|[\\\\/]|$)"
        }
      }
    ]
  },
  "Settings": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "schemaVersion",
      "revision",
      "locale",
      "theme",
      "onboardingComplete",
      "installStrategy",
      "runtimeMode",
      "runtimeRoot",
      "projectRoot",
      "dataRoot"
    ],
    "properties": {
      "schemaVersion": {
        "const": 1
      },
      "revision": {
        "type": "integer",
        "minimum": 0
      },
      "locale": {
        "enum": [
          "zh-CN",
          "en"
        ]
      },
      "theme": {
        "enum": [
          "system",
          "light",
          "dark"
        ]
      },
      "onboardingComplete": {
        "type": "boolean"
      },
      "installStrategy": {
        "enum": [
          "hybrid",
          "portable",
          "system"
        ]
      },
      "runtimeMode": {
        "enum": [
          "managed",
          "system",
          "custom"
        ]
      },
      "runtimeRoot": {
        "$ref": "#/$defs/RootPreference"
      },
      "projectRoot": {
        "$ref": "#/$defs/RootPreference"
      },
      "dataRoot": {
        "$ref": "#/$defs/RootPreference"
      }
    }
  },
  "SettingsPatch": {
    "type": "object",
    "additionalProperties": false,
    "properties": {
      "schemaVersion": {
        "const": 1
      },
      "revision": {
        "type": "integer",
        "minimum": 0
      },
      "locale": {
        "enum": [
          "zh-CN",
          "en"
        ]
      },
      "theme": {
        "enum": [
          "system",
          "light",
          "dark"
        ]
      },
      "onboardingComplete": {
        "type": "boolean"
      },
      "installStrategy": {
        "enum": [
          "hybrid",
          "portable",
          "system"
        ]
      },
      "runtimeMode": {
        "enum": [
          "managed",
          "system",
          "custom"
        ]
      },
      "runtimeRoot": {
        "$ref": "#/$defs/RootPreference"
      },
      "projectRoot": {
        "$ref": "#/$defs/RootPreference"
      },
      "dataRoot": {
        "$ref": "#/$defs/RootPreference"
      }
    }
  },
  "InstanceOverrides": {
    "type": "object",
    "additionalProperties": false,
    "properties": {
      "locale": {
        "enum": [
          "zh-CN",
          "en"
        ]
      },
      "theme": {
        "enum": [
          "system",
          "light",
          "dark"
        ]
      },
      "installStrategy": {
        "enum": [
          "hybrid",
          "portable",
          "system"
        ]
      },
      "runtimeMode": {
        "enum": [
          "managed",
          "system",
          "custom"
        ]
      },
      "runtimeRoot": {
        "$ref": "#/$defs/RootPreference"
      },
      "projectRoot": {
        "$ref": "#/$defs/RootPreference"
      },
      "dataRoot": {
        "$ref": "#/$defs/RootPreference"
      }
    }
  },
  "InstanceInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "name",
      "framework",
      "projectPath"
    ],
    "properties": {
      "name": {
        "type": "string",
        "minLength": 1,
        "maxLength": 120,
        "pattern": "[^\\u0020\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000]",
        "not": {
          "pattern": "[\\u0000-\\u001f\\u007f-\\u009f]"
        },
        "description": "Nonblank after trimming Unicode White_Space, no control characters, at most 120 UTF-8 bytes. JSON Schema maxLength counts code points; the server and development Mock separately enforce bytes."
      },
      "framework": {
        "type": "string",
        "minLength": 1,
        "maxLength": 64,
        "not": {
          "pattern": "[\\u0000-\\u001f\\u007f-\\u009f]"
        },
        "description": "Nonempty, no control characters, at most 64 UTF-8 bytes. JSON Schema maxLength counts code points; the server and development Mock separately enforce bytes."
      },
      "projectPath": {
        "type": "string",
        "minLength": 1,
        "maxLength": 4096,
        "not": {
          "pattern": "[\\u0000-\\u001f\\u007f-\\u009f]"
        },
        "description": "Absolute path on the owning host, without control characters, at most 4096 UTF-8 bytes. The server and development Mock separately enforce the host platform and UTF-8 byte limit; JSON Schema maxLength counts code points. Unlike RootPreference, registration follows the host's absolute-path syntax without normalizing components or checking the filesystem."
      },
      "overrides": {
        "$ref": "#/$defs/InstanceOverrides"
      },
      "executionMode": {
        "$ref": "#/$defs/ExecutionMode"
      }
    }
  },
  "ExecutionMode": {
    "enum": [
      "normal",
      "isolated"
    ]
  },
  "Instance": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "index",
      "name",
      "framework",
      "projectPath",
      "overrides",
      "effectiveSettings",
      "desiredState",
      "observedState",
      "bridgeConnectivity",
      "createdAt"
    ],
    "properties": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "index": {
        "type": "integer",
        "minimum": 1
      },
      "name": {
        "type": "string"
      },
      "framework": {
        "type": "string"
      },
      "projectPath": {
        "type": "string"
      },
      "overrides": {
        "$ref": "#/$defs/InstanceOverrides"
      },
      "effectiveSettings": {
        "anyOf": [
          {
            "$ref": "#/$defs/Settings"
          },
          {
            "type": "null"
          }
        ]
      },
      "desiredState": {
        "enum": [
          "stopped",
          "running"
        ]
      },
      "observedState": {
        "enum": [
          "unknown",
          "starting",
          "running",
          "stopping",
          "stopped",
          "failed",
          "backoff"
        ]
      },
      "bridgeConnectivity": {
        "enum": [
          "unavailable",
          "connecting",
          "ready",
          "stale",
          "incompatible"
        ]
      },
      "createdAt": {
        "type": "integer",
        "minimum": 0
      }
    }
  },
  "InstancePage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "items": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/Instance"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      }
    }
  },
  "InstanceName": {
    "type": "string",
    "minLength": 1,
    "maxLength": 120,
    "pattern": "[^\\u0020\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000]",
    "not": {
      "pattern": "[\\u0000-\\u001f\\u007f-\\u009f]"
    },
    "description": "Nonblank after trimming Unicode White_Space, control-free, with a 120 UTF-8 byte server/Mock bound in addition to JSON Schema maxLength."
  },
  "InstanceProjectPath": {
    "type": "string",
    "minLength": 1,
    "maxLength": 4096,
    "not": {
      "pattern": "[\\u0000-\\u001f\\u007f-\\u009f]"
    },
    "description": "Absolute path on the owning host; server and Mock enforce native syntax and at most 4096 UTF-8 bytes. This value alone does not authorize access; the service revalidates physical identity and rejects unsafe links."
  },
  "InspectInstanceInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "projectPath",
      "gitRuntimeId",
      "confirmed"
    ],
    "properties": {
      "projectPath": {
        "$ref": "#/$defs/InstanceProjectPath"
      },
      "gitRuntimeId": {
        "$ref": "#/$defs/ManagedId"
      },
      "confirmed": {
        "const": true
      },
      "name": {
        "anyOf": [
          {
            "$ref": "#/$defs/InstanceName"
          },
          {
            "type": "null"
          }
        ]
      },
      "executionMode": {
        "$ref": "#/$defs/ExecutionMode"
      }
    }
  },
  "ImportInstanceInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "projectPath",
      "gitRuntimeId",
      "confirmed",
      "name"
    ],
    "properties": {
      "projectPath": {
        "$ref": "#/$defs/InstanceProjectPath"
      },
      "gitRuntimeId": {
        "$ref": "#/$defs/ManagedId"
      },
      "confirmed": {
        "const": true
      },
      "name": {
        "$ref": "#/$defs/InstanceName"
      },
      "executionMode": {
        "$ref": "#/$defs/ExecutionMode"
      }
    }
  },
  "InstancePlanInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "name",
      "framework",
      "projectPath",
      "gitRuntimeId",
      "nodeRuntimeId",
      "pnpmRuntimeId",
      "bridgeRequested",
      "confirmed"
    ],
    "properties": {
      "name": {
        "$ref": "#/$defs/InstanceName"
      },
      "framework": {
        "enum": [
          "trss",
          "miao"
        ]
      },
      "projectPath": {
        "$ref": "#/$defs/InstanceProjectPath"
      },
      "gitRuntimeId": {
        "$ref": "#/$defs/ManagedId"
      },
      "nodeRuntimeId": {
        "$ref": "#/$defs/ManagedId"
      },
      "pnpmRuntimeId": {
        "$ref": "#/$defs/ManagedId"
      },
      "bridgeRequested": {
        "type": "boolean",
        "description": "Record the user's Bridge preference during review; true alone does not authorize installation."
      },
      "prepareDependencies": {
        "type": "boolean",
        "default": false,
        "description": "Opt in to the reviewed frozen dependency stage on native Windows x64. Requires Node 24.14.1, pnpm 10.32.1 and explicit review; all dependency lifecycle scripts stay disabled."
      },
      "prepareNativeAddons": {
        "type": "boolean",
        "default": false,
        "description": "With prepareDependencies and framework=miao on Windows x64, opt in to fetch, verify, check and install the pinned sqlite3 N-API binary. Omit to preserve dependency-only behavior. Requires explicit plan confirmation."
      },
      "installBridge": {
        "type": "boolean",
        "default": false,
        "description": "With prepareDependencies and bridgeRequested on Windows x64 IPC, include the bundled Bridge in plan confirmation and configure it for the registered instance. Does not start a session; advanced monitoring stays off."
      },
      "managedLaunch": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "databaseRuntimeId",
          "browserRuntimeId"
        ],
        "properties": {
          "databaseRuntimeId": {
            "$ref": "#/$defs/ManagedId"
          },
          "browserRuntimeId": {
            "$ref": "#/$defs/ManagedId"
          }
        },
        "description": "Windows x64 only. Bind healthy managed Redis and browser components for an explicit later default start. Does not start the framework or log in an account."
      },
      "confirmed": {
        "const": true
      },
      "executionMode": {
        "$ref": "#/$defs/ExecutionMode"
      }
    },
    "if": {
      "required": [
        "prepareNativeAddons"
      ],
      "properties": {
        "prepareNativeAddons": {
          "const": true
        }
      }
    },
    "then": {
      "required": [
        "prepareDependencies"
      ],
      "properties": {
        "prepareDependencies": {
          "const": true
        },
        "framework": {
          "const": "miao"
        }
      }
    },
    "allOf": [
      {
        "if": {
          "required": [
            "installBridge"
          ],
          "properties": {
            "installBridge": {
              "const": true
            }
          }
        },
        "then": {
          "required": [
            "prepareDependencies",
            "bridgeRequested"
          ],
          "properties": {
            "prepareDependencies": {
              "const": true
            },
            "bridgeRequested": {
              "const": true
            }
          }
        }
      },
      {
        "if": {
          "required": [
            "managedLaunch"
          ],
          "properties": {
            "managedLaunch": {
              "type": "object"
            }
          }
        },
        "then": {
          "required": [
            "prepareDependencies"
          ],
          "properties": {
            "prepareDependencies": {
              "const": true
            }
          }
        }
      },
      {
        "if": {
          "required": [
            "managedLaunch",
            "framework"
          ],
          "properties": {
            "managedLaunch": {
              "type": "object"
            },
            "framework": {
              "const": "miao"
            }
          }
        },
        "then": {
          "required": [
            "prepareNativeAddons"
          ],
          "properties": {
            "prepareNativeAddons": {
              "const": true
            }
          }
        }
      }
    ]
  },
  "ApplyPlanInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "planId",
      "confirmed"
    ],
    "properties": {
      "planId": {
        "$ref": "#/$defs/ManagedId"
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "InstanceActionInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "confirmed"
    ],
    "properties": {
      "confirmed": {
        "const": true
      }
    }
  },
  "OwnerShutdownInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "confirmed"
    ],
    "properties": {
      "confirmed": {
        "const": true
      },
      "onlyIfIdle": {
        "const": true
      }
    }
  },
  "OwnerState": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "stopping"
    ],
    "properties": {
      "stopping": {
        "type": "boolean"
      }
    }
  },
  "OwnerStopping": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "stopping"
    ],
    "properties": {
      "stopping": {
        "const": true
      }
    }
  },
  "InstanceDatabase": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "mode",
      "host",
      "port"
    ],
    "properties": {
      "mode": {
        "enum": [
          "disabled",
          "managed",
          "external"
        ]
      },
      "host": {
        "const": "127.0.0.1"
      },
      "port": {
        "type": "integer",
        "minimum": 0,
        "maximum": 65535
      }
    },
    "allOf": [
      {
        "if": {
          "properties": {
            "mode": {
              "const": "external"
            }
          }
        },
        "then": {
          "properties": {
            "port": {
              "type": "integer",
              "minimum": 1
            }
          }
        }
      }
    ],
    "description": "Loopback only. Managed mode owns a private authenticated database; port zero requests allocation. External mode requires an explicit port and is not stopped by Tsukimi. Credentials are not part of this configuration."
  },
  "RestartPolicy": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "enabled",
      "maxAttempts",
      "windowSeconds",
      "baseDelayMs",
      "maxDelayMs",
      "stopTimeoutMs"
    ],
    "properties": {
      "enabled": {
        "type": "boolean"
      },
      "maxAttempts": {
        "type": "integer",
        "minimum": 0,
        "maximum": 10
      },
      "windowSeconds": {
        "type": "integer",
        "minimum": 10,
        "maximum": 3600
      },
      "baseDelayMs": {
        "type": "integer",
        "minimum": 100,
        "maximum": 60000
      },
      "maxDelayMs": {
        "type": "integer",
        "minimum": 100,
        "maximum": 300000
      },
      "stopTimeoutMs": {
        "type": "integer",
        "minimum": 100,
        "maximum": 30000
      }
    },
    "description": "Opt-in bounded exponential crash retry within a sliding window; maxDelayMs must not be smaller than baseDelayMs. Manual stop intent supersedes automatic retries."
  },
  "LogPolicy": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "maxBytes",
      "maxRows"
    ],
    "properties": {
      "maxBytes": {
        "type": "integer",
        "minimum": 65536,
        "maximum": 67108864
      },
      "maxRows": {
        "type": "integer",
        "minimum": 100,
        "maximum": 100000
      }
    }
  },
  "TerminalSize": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "columns",
      "rows"
    ],
    "properties": {
      "columns": {
        "type": "integer",
        "minimum": 20,
        "maximum": 500
      },
      "rows": {
        "type": "integer",
        "minimum": 5,
        "maximum": 200
      }
    }
  },
  "InstanceEnvironment": {
    "type": "object",
    "maxProperties": 32,
    "propertyNames": {
      "type": "string",
      "pattern": "^[A-Za-z_][A-Za-z0-9_]{0,63}$"
    },
    "additionalProperties": {
      "type": "string",
      "maxLength": 2048,
      "not": {
        "pattern": "\\u0000"
      }
    },
    "description": "Ordinary child-only overrides, at most 2048 UTF-8 bytes per value. The service and development Mock reject executable search paths, reserved tool/manager variables and credential-like keys, irrespective of case. Never include credentials."
  },
  "InstanceConfiguration": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "revision",
      "notes",
      "icon",
      "inheritEnvironment",
      "environment",
      "entrypoint",
      "arguments",
      "cwd",
      "database",
      "restart",
      "logs",
      "terminal",
      "bridgeRequested"
    ],
    "properties": {
      "revision": {
        "type": "integer",
        "minimum": 0,
        "maximum": 9007199254740991
      },
      "notes": {
        "type": "string",
        "maxLength": 2048,
        "not": {
          "pattern": "\\u0000"
        }
      },
      "icon": {
        "type": [
          "string",
          "null"
        ],
        "maxLength": 256,
        "not": {
          "type": "string",
          "pattern": "[\\u0000-\\u001f\\u007f-\\u009f]"
        }
      },
      "inheritEnvironment": {
        "type": "boolean",
        "description": "When enabled, only allowlisted ordinary variables are inherited by the child, not the full parent environment."
      },
      "environment": {
        "$ref": "#/$defs/InstanceEnvironment"
      },
      "entrypoint": {
        "anyOf": [
          {
            "$ref": "#/$defs/ProjectRelativePath",
            "type": "string",
            "pattern": "\\.(?:js|mjs|cjs)$"
          },
          {
            "type": "null"
          }
        ]
      },
      "arguments": {
        "type": "array",
        "maxItems": 32,
        "items": {
          "type": "string",
          "maxLength": 1024,
          "not": {
            "pattern": "\\u0000"
          }
        }
      },
      "cwd": {
        "anyOf": [
          {
            "$ref": "#/$defs/ProjectRelativePath"
          },
          {
            "const": "."
          }
        ]
      },
      "database": {
        "$ref": "#/$defs/InstanceDatabase"
      },
      "restart": {
        "$ref": "#/$defs/RestartPolicy"
      },
      "logs": {
        "$ref": "#/$defs/LogPolicy"
      },
      "terminal": {
        "$ref": "#/$defs/TerminalSize"
      },
      "bridgeRequested": {
        "type": "boolean",
        "description": "True is not an install flag in Phase 03; saving true returns BRIDGE_NOT_AVAILABLE."
      }
    },
    "allOf": [
      {
        "if": {
          "properties": {
            "entrypoint": {
              "type": "null"
            }
          }
        },
        "then": {
          "properties": {
            "arguments": {
              "type": "array",
              "maxItems": 0
            },
            "cwd": {
              "const": "."
            }
          }
        }
      }
    ],
    "description": "Local configuration; notes (2048), icon (256) and argument (1024) size bounds are UTF-8 bytes on the service and Mock. A custom entrypoint is a project-relative JavaScript file, never a shell or external executable. Managed runtime isolation is not a security sandbox."
  },
  "ConfigurationInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "configuration",
      "confirmed"
    ],
    "properties": {
      "configuration": {
        "$ref": "#/$defs/InstanceConfiguration"
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "ProcessIdentity": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "pid",
      "creationToken"
    ],
    "properties": {
      "pid": {
        "type": "integer",
        "minimum": 1,
        "maximum": 4294967295
      },
      "creationToken": {
        "type": "string",
        "minLength": 1
      }
    },
    "description": "Operating-system PID and opaque creation identity. PID alone does not establish ownership. This DTO cannot be passed to an arbitrary-process control endpoint."
  },
  "InstanceProcess": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "state",
      "desiredState",
      "sessionId",
      "generation",
      "process",
      "databaseProcess",
      "databasePort",
      "runtimeIds",
      "startedAt",
      "endedAt",
      "exitCode",
      "reason",
      "restartAt"
    ],
    "properties": {
      "state": {
        "enum": [
          "unknown",
          "starting",
          "running",
          "stopping",
          "stopped",
          "failed",
          "backoff"
        ]
      },
      "desiredState": {
        "enum": [
          "stopped",
          "running"
        ]
      },
      "frameworkPhase": {
        "enum": [
          "initializing",
          "awaiting_account",
          "initialized",
          "initialized_without_account"
        ],
        "description": "Optional, authenticated, current managed framework session stage. Initialization does not mean an account is online."
      },
      "sessionId": {
        "anyOf": [
          {
            "$ref": "#/$defs/ManagedId"
          },
          {
            "type": "null"
          }
        ]
      },
      "generation": {
        "type": "integer",
        "minimum": 0,
        "maximum": 9007199254740991
      },
      "process": {
        "anyOf": [
          {
            "$ref": "#/$defs/ProcessIdentity"
          },
          {
            "type": "null"
          }
        ]
      },
      "databaseProcess": {
        "anyOf": [
          {
            "$ref": "#/$defs/ProcessIdentity"
          },
          {
            "type": "null"
          }
        ]
      },
      "databasePort": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 1,
        "maximum": 65535
      },
      "runtimeIds": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/ManagedId"
        }
      },
      "startedAt": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      },
      "endedAt": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      },
      "exitCode": {
        "type": [
          "integer",
          "null"
        ]
      },
      "reason": {
        "type": [
          "string",
          "null"
        ]
      },
      "restartAt": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 0
      }
    },
    "description": "Latest owned-session observation with Unix millisecond timestamps. PID/identity and sessionId can describe a preceding ended session; only the current active session can accept terminal actions. Unknown exit intent is not inferred from exit code."
  },
  "InstanceMetrics": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "sessionId",
      "sampleAt",
      "processes",
      "residentBytes",
      "cpuTimeMs",
      "uptimeMs",
      "complete",
      "limitations"
    ],
    "properties": {
      "sessionId": {
        "$ref": "#/$defs/ManagedId"
      },
      "sampleAt": {
        "type": "integer",
        "minimum": 0
      },
      "processes": {
        "type": "array",
        "maxItems": 256,
        "items": {
          "$ref": "#/$defs/ProcessIdentity"
        }
      },
      "residentBytes": {
        "type": "integer",
        "minimum": 0
      },
      "cpuTimeMs": {
        "type": "integer",
        "minimum": 0
      },
      "uptimeMs": {
        "type": "integer",
        "minimum": 0
      },
      "complete": {
        "type": "boolean"
      },
      "limitations": {
        "type": "array",
        "items": {
          "type": "string"
        }
      }
    }
  },
  "InstanceLogEntry": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "seq",
      "sessionId",
      "timestamp",
      "stream",
      "text"
    ],
    "properties": {
      "seq": {
        "type": "integer",
        "minimum": 1,
        "maximum": 9007199254740991
      },
      "sessionId": {
        "$ref": "#/$defs/ManagedId"
      },
      "timestamp": {
        "type": "integer",
        "minimum": 0
      },
      "stream": {
        "const": "pty"
      },
      "text": {
        "type": "string",
        "maxLength": 2048
      }
    },
    "description": "A merged UTF-8 PTY chunk (not necessarily a line) of at most 2048 UTF-8 bytes; ANSI escapes can be present. Treat third-party output as untrusted text."
  },
  "InstanceLogPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore",
      "earliestSeq",
      "gap"
    ],
    "properties": {
      "items": {
        "type": "array",
        "maxItems": 64,
        "items": {
          "$ref": "#/$defs/InstanceLogEntry"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0,
        "maximum": 9007199254740991
      },
      "hasMore": {
        "type": "boolean"
      },
      "earliestSeq": {
        "type": [
          "integer",
          "null"
        ],
        "minimum": 1,
        "maximum": 9007199254740991
      },
      "gap": {
        "type": "boolean"
      }
    },
    "description": "gap=true means retention removed records after the supplied cursor. Report the gap and continue from cursor, even if items is empty. earliestSeq=null means no retained chunks. This cursor is not the event stream cursor."
  },
  "TerminalInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "sessionId",
      "input",
      "confirmed"
    ],
    "properties": {
      "sessionId": {
        "$ref": "#/$defs/ManagedId"
      },
      "input": {
        "type": "string",
        "minLength": 1,
        "maxLength": 4096,
        "not": {
          "pattern": "\\u0000"
        },
        "description": "At most 4096 UTF-8 bytes; control sequences other than NUL are allowed for PTY input. Never put input text in URLs, audit events or task results."
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "ResizeInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "sessionId",
      "columns",
      "rows",
      "confirmed"
    ],
    "properties": {
      "sessionId": {
        "$ref": "#/$defs/ManagedId"
      },
      "columns": {
        "type": "integer",
        "minimum": 20,
        "maximum": 500
      },
      "rows": {
        "type": "integer",
        "minimum": 5,
        "maximum": 200
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "TerminalSession": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "sessionId"
    ],
    "properties": {
      "sessionId": {
        "$ref": "#/$defs/ManagedId"
      }
    }
  },
  "TerminalInputReceipt": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "sessionId",
      "deliveryState",
      "errorCode"
    ],
    "properties": {
      "sessionId": {
        "$ref": "#/$defs/ManagedId"
      },
      "deliveryState": {
        "enum": [
          "unknown",
          "queued",
          "not_sent"
        ]
      },
      "errorCode": {
        "type": [
          "string",
          "null"
        ]
      }
    },
    "description": "The owner commits an unknown receipt and bounded audit before one queue attempt, then records queued or not_sent in a separate transaction. Failure to persist that outcome leaves unknown. Reusing the same idempotency key replays the persisted receipt without sending text again. queued is queue acceptance, not evidence of framework execution. Input text is never included in receipts or audit."
  },
  "FileListInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "confirmed"
    ],
    "properties": {
      "path": {
        "anyOf": [
          {
            "$ref": "#/$defs/ProjectRelativePath"
          },
          {
            "const": "."
          }
        ]
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "FileReadInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "confirmed"
    ],
    "properties": {
      "path": {
        "$ref": "#/$defs/ProjectRelativePath"
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "FileWriteInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path",
      "confirmed",
      "content",
      "expectedSha256"
    ],
    "properties": {
      "path": {
        "$ref": "#/$defs/ProjectRelativePath"
      },
      "confirmed": {
        "const": true
      },
      "content": {
        "type": "string",
        "maxLength": 8192,
        "not": {
          "pattern": "\\u0000"
        },
        "description": "At most 8192 UTF-8 bytes. JSON body remains subject to the overall serialization size limit."
      },
      "expectedSha256": {
        "$ref": "#/$defs/Sha256Digest"
      }
    }
  },
  "Sha256Digest": {
    "type": "string",
    "pattern": "^[a-f0-9]{64}$"
  },
  "FileReadResult": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "content",
      "sha256"
    ],
    "properties": {
      "content": {
        "type": "string",
        "maxLength": 8192
      },
      "sha256": {
        "$ref": "#/$defs/Sha256Digest"
      }
    }
  },
  "FileDigest": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "sha256"
    ],
    "properties": {
      "sha256": {
        "$ref": "#/$defs/Sha256Digest"
      }
    }
  },
  "ProbeInput": {
    "type": "object",
    "additionalProperties": false,
    "properties": {
      "blocks": {
        "type": "integer",
        "minimum": 1,
        "maximum": 4096,
        "default": 64
      },
      "delayMs": {
        "type": "integer",
        "minimum": 0,
        "maximum": 100,
        "default": 5
      },
      "resource": {
        "type": "string",
        "minLength": 1,
        "maxLength": 64,
        "pattern": "^[a-zA-Z0-9._:-]+$",
        "default": "probe"
      }
    }
  },
  "TaskAccepted": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "taskId"
    ],
    "properties": {
      "taskId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    }
  },
  "Task": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "index",
      "kind",
      "state",
      "attempt",
      "retryOf",
      "resource",
      "progress",
      "createdAt",
      "updatedAt",
      "result",
      "error"
    ],
    "properties": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "index": {
        "type": "integer",
        "minimum": 1
      },
      "kind": {
        "enum": [
          "probe.sha256",
          "runtime.install",
          "runtime.import",
          "runtime.health",
          "runtime.repair",
          "runtime.uninstall",
          "runtime.export",
          "runtime.register",
          "network.probe",
          "market.sync",
          "market.resolve",
          "instance.protection",
          "instance.marketPluginPlan",
          "instance.marketPluginApply",
          "instance.inspect",
          "instance.import",
          "instance.plan",
          "instance.install",
          "instance.start",
          "instance.stop",
          "instance.restart",
          "instance.forget",
          "instance.autoStart",
          "instance.configEdit",
          "instance.guobaSave",
          "instance.pluginScan",
          "instance.pluginPlan",
          "instance.pluginApply",
          "instance.dependencyPlan",
          "instance.dependencyApply",
          "instance.sqliteBackup",
          "instance.sqliteRestore",
          "instance.scheduledRestart",
          "instance.scheduledSqliteBackup",
          "instance.snapshotCreate",
          "instance.snapshotRestore",
          "instance.migrationExport",
          "instance.migrationImport"
        ]
      },
      "state": {
        "enum": [
          "pending",
          "running",
          "paused",
          "cancel_requested",
          "succeeded",
          "failed",
          "cancelled",
          "interrupted"
        ]
      },
      "attempt": {
        "type": "integer",
        "minimum": 1
      },
      "retryOf": {
        "type": [
          "string",
          "null"
        ]
      },
      "resource": {
        "type": "string"
      },
      "progress": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "completed",
          "total",
          "unit"
        ],
        "properties": {
          "completed": {
            "type": "integer",
            "minimum": 0
          },
          "total": {
            "type": "integer",
            "minimum": 0
          },
          "unit": {
            "enum": [
              "blocks",
              "bytes",
              "items"
            ]
          },
          "stage": {
            "type": "string",
            "minLength": 1
          },
          "bytes": {
            "type": "integer",
            "minimum": 0
          },
          "totalBytes": {
            "type": [
              "integer",
              "null"
            ],
            "minimum": 0
          },
          "speedBytesPerSecond": {
            "type": [
              "number",
              "null"
            ],
            "minimum": 0
          },
          "etaSeconds": {
            "type": [
              "number",
              "null"
            ],
            "minimum": 0
          }
        },
        "description": "Probe retains completed/total/unit=blocks. Runtime/network tasks add observed stage and byte counters. Null or absent totals, speed and ETA mean unknown, never a fabricated percentage. Stage may restart for verification or a new artifact."
      },
      "createdAt": {
        "type": "integer",
        "minimum": 0
      },
      "updatedAt": {
        "type": "integer",
        "minimum": 0
      },
      "result": {
        "anyOf": [
          {
            "type": "null"
          },
          {
            "type": "object",
            "additionalProperties": {
              "$ref": "#/$defs/JsonValue"
            },
            "properties": {
              "sha256": {
                "type": "string",
                "pattern": "^[a-f0-9]{64}$"
              }
            }
          }
        ],
        "description": "Operation-specific committed result; describes only actions actually completed. taskId acceptance is not installation or start success. instance.* results and errors are local-only and excluded from nonlocal lists/snapshots; direct reads or action replay are not authorized through HTTP."
      },
      "error": {
        "anyOf": [
          {
            "type": "null"
          },
          {
            "type": "object",
            "additionalProperties": false,
            "required": [
              "code",
              "message"
            ],
            "properties": {
              "code": {
                "type": "string"
              },
              "message": {
                "type": "string"
              },
              "detail": {
                "$ref": "#/$defs/JsonValue"
              },
              "retryable": {
                "type": "boolean"
              },
              "diagnostics": {
                "$ref": "#/$defs/JsonValue"
              }
            }
          }
        ]
      }
    }
  },
  "TaskPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "items": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/Task"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      }
    }
  },
  "Event": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "seq",
      "timestamp",
      "type",
      "hostId",
      "instanceId",
      "taskId",
      "data"
    ],
    "properties": {
      "seq": {
        "type": "integer",
        "minimum": 1
      },
      "timestamp": {
        "type": "integer",
        "minimum": 0
      },
      "type": {
        "enum": [
          "settings.updated",
          "instance.registered",
          "task.pending",
          "task.running",
          "task.progress",
          "task.cancel_requested",
          "task.succeeded",
          "task.failed",
          "task.cancelled",
          "task.interrupted",
          "runtime.updated",
          "runtime.removed",
          "runtime.bindings.updated",
          "network.settings.updated",
          "instance.configuration",
          "instance.terminalInput",
          "instance.fileEdited",
          "instance.imported",
          "instance.forgotten",
          "instance.logStorageFailed",
          "instance.logTailLost",
          "instance.ownerInterrupted",
          "instance.stopRequested",
          "instance.starting",
          "instance.started",
          "instance.startFailed",
          "instance.exited",
          "instance.stopped",
          "instance.bridgeConfigured",
          "instance.bridgeConnectivity",
          "instance.configEdited",
          "instance.guobaGrant",
          "instance.guobaSaved",
          "plugin.protectionChanged",
          "instance.pluginChanged",
          "instance.dependenciesChanged",
          "instance.diagnosticRepair",
          "instance.sqliteBackedUp",
          "instance.sqliteRestored",
          "instance.scheduleConfigured",
          "instance.redisWriteReserved",
          "instance.snapshotCreated",
          "instance.snapshotRestored",
          "instance.migrationExported",
          "instance.migrationImported",
          "instance.migrationActivated",
          "instance.isolationChanged"
        ]
      },
      "hostId": {
        "anyOf": [
          {
            "const": "local"
          },
          {
            "$ref": "#/$defs/RemoteHostId"
          }
        ]
      },
      "instanceId": {
        "type": [
          "string",
          "null"
        ]
      },
      "taskId": {
        "type": [
          "string",
          "null"
        ]
      },
      "data": {
        "type": "object",
        "additionalProperties": {
          "$ref": "#/$defs/JsonValue"
        }
      }
    }
  },
  "EventPage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "items": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/Event"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      }
    }
  },
  "Snapshot": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "cursor",
      "settings",
      "instances",
      "tasks"
    ],
    "properties": {
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "settings": {
        "anyOf": [
          {
            "$ref": "#/$defs/Settings"
          },
          {
            "type": "null"
          }
        ]
      },
      "instances": {
        "type": "array",
        "maxItems": 1000,
        "items": {
          "$ref": "#/$defs/Instance"
        }
      },
      "tasks": {
        "type": "array",
        "maxItems": 1000,
        "items": {
          "$ref": "#/$defs/Task"
        }
      }
    }
  },
  "StreamMessage": {
    "oneOf": [
      {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "kind",
          "event"
        ],
        "properties": {
          "kind": {
            "const": "event"
          },
          "event": {
            "$ref": "#/$defs/Event"
          }
        }
      },
      {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "kind",
          "reason"
        ],
        "properties": {
          "kind": {
            "const": "resync"
          },
          "reason": {
            "type": "string",
            "minLength": 1
          }
        }
      },
      {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "kind",
          "uptimeMs",
          "activeSessions"
        ],
        "properties": {
          "kind": {
            "const": "telemetry"
          },
          "uptimeMs": {
            "type": "integer",
            "minimum": 0
          },
          "activeSessions": {
            "type": "integer",
            "minimum": 0
          }
        }
      },
      {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "kind",
          "level",
          "message"
        ],
        "properties": {
          "kind": {
            "const": "log"
          },
          "level": {
            "const": "info"
          },
          "message": {
            "type": "string"
          }
        }
      }
    ]
  },
  "ApiErrorBody": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "code",
      "message",
      "detail",
      "retryable",
      "suggestedActions",
      "requestId"
    ],
    "properties": {
      "code": {
        "type": "string",
        "minLength": 1
      },
      "message": {
        "type": "string"
      },
      "detail": {
        "$ref": "#/$defs/JsonValue"
      },
      "retryable": {
        "type": "boolean"
      },
      "suggestedActions": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "requestId": {
        "type": "string",
        "minLength": 1
      }
    }
  },
  "ManifestProvider": {
    "enum": [
      "node",
      "git",
      "pnpm",
      "redis_windows",
      "valkey",
      "browser",
      "fonts",
      "ffmpeg"
    ],
    "description": "Fixed runtime library provider IDs. Catalog redis_windows refers to the required redis-windows community build; catalog presence is not native platform support."
  },
  "RuntimeTarget": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "os",
      "arch",
      "abi",
      "minimumOs"
    ],
    "properties": {
      "os": {
        "type": "string"
      },
      "arch": {
        "type": "string"
      },
      "abi": {
        "type": "string"
      },
      "minimumOs": {
        "type": [
          "string",
          "null"
        ]
      }
    }
  },
  "RuntimeIntegrity": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "sha256",
      "sha512Sri",
      "provenance",
      "evidenceUrl",
      "publisherSignature"
    ],
    "properties": {
      "sha256": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}$"
      },
      "sha512Sri": {
        "type": [
          "string",
          "null"
        ]
      },
      "provenance": {
        "type": "string"
      },
      "evidenceUrl": {
        "type": "string"
      },
      "publisherSignature": {
        "type": [
          "string",
          "null"
        ]
      }
    },
    "description": "Trust comes from the verified catalog and upstream evidence, not from a mirror's claimed digest. Null publisherSignature means no verified publisher signature is claimed."
  },
  "RuntimeLicense": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "summary",
      "notices",
      "reviewStatus",
      "redistributionAllowed",
      "personalOfflineBackupAllowed"
    ],
    "properties": {
      "summary": {
        "type": "string"
      },
      "notices": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "reviewStatus": {
        "type": "string"
      },
      "redistributionAllowed": {
        "type": "boolean"
      },
      "personalOfflineBackupAllowed": {
        "type": "boolean"
      }
    }
  },
  "RuntimeManifest": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "schemaVersion",
      "id",
      "provider",
      "version",
      "target",
      "source",
      "mirrors",
      "archiveFormat",
      "archiveBytes",
      "expandedBytes",
      "maxFiles",
      "maxExpandedBytes",
      "stripPrefix",
      "entrypoints",
      "integrity",
      "license",
      "dependencies",
      "environment",
      "securityStatus",
      "reviewedAt",
      "upstreamRevision"
    ],
    "properties": {
      "schemaVersion": {
        "const": 1
      },
      "id": {
        "type": "string",
        "minLength": 1
      },
      "provider": {
        "$ref": "#/$defs/ManifestProvider"
      },
      "version": {
        "type": "string"
      },
      "target": {
        "$ref": "#/$defs/RuntimeTarget"
      },
      "source": {
        "type": "string"
      },
      "mirrors": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "archiveFormat": {
        "enum": [
          "zip",
          "tar_gz",
          "tar_xz"
        ]
      },
      "archiveBytes": {
        "type": "integer",
        "minimum": 0
      },
      "expandedBytes": {
        "type": "integer",
        "minimum": 0
      },
      "maxFiles": {
        "type": "integer",
        "minimum": 1
      },
      "maxExpandedBytes": {
        "type": "integer",
        "minimum": 1
      },
      "stripPrefix": {
        "type": [
          "string",
          "null"
        ]
      },
      "entrypoints": {
        "type": "object",
        "additionalProperties": {
          "type": "string"
        }
      },
      "integrity": {
        "$ref": "#/$defs/RuntimeIntegrity"
      },
      "license": {
        "$ref": "#/$defs/RuntimeLicense"
      },
      "dependencies": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "environment": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "securityStatus": {
        "type": "string"
      },
      "reviewedAt": {
        "type": "integer",
        "minimum": 0
      },
      "upstreamRevision": {
        "type": "string"
      }
    },
    "description": "Verified fixed-provider manifest. Environment entries and entrypoints describe audited provider behavior, not arbitrary executable commands or scripts. Each component's license and target must be checked independently."
  },
  "RuntimeCatalog": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items"
    ],
    "properties": {
      "items": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/RuntimeManifest"
        }
      }
    }
  },
  "DetectedRuntimeComponent": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "provider",
      "path",
      "version",
      "status",
      "reason"
    ],
    "properties": {
      "provider": {
        "$ref": "#/$defs/ManifestProvider"
      },
      "path": {
        "type": [
          "string",
          "null"
        ]
      },
      "version": {
        "type": [
          "string",
          "null"
        ]
      },
      "status": {
        "type": "string"
      },
      "reason": {
        "type": [
          "string",
          "null"
        ]
      }
    }
  },
  "PlatformReport": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "os",
      "arch",
      "processArch",
      "abi",
      "kernel",
      "libcVersion",
      "availableBytes",
      "writable",
      "nativeExecution",
      "desktopDependencies",
      "systemCandidates",
      "limitations"
    ],
    "properties": {
      "os": {
        "type": "string"
      },
      "arch": {
        "type": "string"
      },
      "processArch": {
        "type": "string"
      },
      "abi": {
        "type": "string"
      },
      "kernel": {
        "type": "string"
      },
      "libcVersion": {
        "type": [
          "string",
          "null"
        ]
      },
      "availableBytes": {
        "type": "integer",
        "minimum": 0
      },
      "writable": {
        "type": "boolean"
      },
      "nativeExecution": {
        "type": "boolean"
      },
      "desktopDependencies": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/DetectedRuntimeComponent"
        }
      },
      "systemCandidates": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/DetectedRuntimeComponent"
        }
      },
      "limitations": {
        "type": "array",
        "items": {
          "type": "string"
        }
      }
    }
  },
  "RuntimeHealthReport": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "healthy",
      "provider",
      "observedVersion",
      "checks",
      "warnings",
      "checkedAt"
    ],
    "properties": {
      "healthy": {
        "type": "boolean"
      },
      "provider": {
        "$ref": "#/$defs/ManifestProvider"
      },
      "observedVersion": {
        "type": "string"
      },
      "checks": {
        "type": "object",
        "additionalProperties": {
          "$ref": "#/$defs/JsonValue"
        }
      },
      "warnings": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "checkedAt": {
        "type": "integer",
        "minimum": 0
      }
    }
  },
  "Runtime": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "id",
      "index",
      "manifestId",
      "provider",
      "version",
      "target",
      "location",
      "ownership",
      "health",
      "references",
      "createdAt"
    ],
    "properties": {
      "id": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      },
      "index": {
        "type": "integer",
        "minimum": 1
      },
      "manifestId": {
        "type": [
          "string",
          "null"
        ]
      },
      "provider": {
        "type": "string"
      },
      "version": {
        "type": "string"
      },
      "target": {
        "type": "string"
      },
      "location": {
        "type": "string"
      },
      "ownership": {
        "enum": [
          "managed",
          "system",
          "custom"
        ]
      },
      "health": {
        "anyOf": [
          {
            "type": "object",
            "additionalProperties": {
              "$ref": "#/$defs/JsonValue"
            }
          },
          {
            "type": "null"
          }
        ]
      },
      "references": {
        "type": "integer",
        "minimum": 0
      },
      "createdAt": {
        "type": "integer",
        "minimum": 0
      }
    }
  },
  "RuntimePage": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "items",
      "cursor",
      "hasMore"
    ],
    "properties": {
      "items": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/Runtime"
        }
      },
      "cursor": {
        "type": "integer",
        "minimum": 0
      },
      "hasMore": {
        "type": "boolean"
      }
    }
  },
  "RuntimePlanInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "manifestIds"
    ],
    "properties": {
      "manifestIds": {
        "type": "array",
        "minItems": 1,
        "maxItems": 16,
        "uniqueItems": true,
        "items": {
          "type": "string",
          "minLength": 1
        }
      },
      "confirmed": {
        "type": "boolean",
        "default": false,
        "description": "Optional for planning; obtaining a plan does not authorize an installation."
      }
    }
  },
  "RuntimePlan": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "manifestIds",
      "downloadBytes",
      "expandedBytes",
      "requiredBytes",
      "availableBytes",
      "runtimeRoot",
      "installStrategy",
      "warnings"
    ],
    "properties": {
      "manifestIds": {
        "type": "array",
        "minItems": 1,
        "maxItems": 16,
        "items": {
          "type": "string",
          "minLength": 1
        }
      },
      "downloadBytes": {
        "type": "integer",
        "minimum": 0
      },
      "expandedBytes": {
        "type": "integer",
        "minimum": 0
      },
      "requiredBytes": {
        "type": "integer",
        "minimum": 0,
        "description": "Conservative batch requirement: two copies of each archive, each manifest's maxExpandedBytes, and 64 MiB per artifact for health checks."
      },
      "availableBytes": {
        "type": "integer",
        "minimum": 0,
        "description": "Minimum free-space observation on the managed runtime volume during this batch preflight; not a reservation."
      },
      "runtimeRoot": {
        "type": "string"
      },
      "installStrategy": {
        "enum": [
          "portable",
          "hybrid",
          "system"
        ]
      },
      "warnings": {
        "type": "array",
        "items": {
          "type": "string"
        }
      }
    }
  },
  "RuntimeInstallInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "manifestIds",
      "confirmed"
    ],
    "properties": {
      "manifestIds": {
        "type": "array",
        "minItems": 1,
        "maxItems": 16,
        "uniqueItems": true,
        "items": {
          "type": "string",
          "minLength": 1
        }
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "RuntimeImportInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "manifestId",
      "fileName",
      "confirmed"
    ],
    "properties": {
      "manifestId": {
        "type": "string",
        "minLength": 1
      },
      "fileName": {
        "type": "string",
        "pattern": "^[a-f0-9]{64}\\.archive$",
        "description": "Must equal the selected verified manifest's SHA-256 plus .archive in the owner's inbox. The owner also checks this digest association; no arbitrary path is accepted."
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "RuntimeActionInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "confirmed"
    ],
    "properties": {
      "confirmed": {
        "const": true
      }
    }
  },
  "RuntimeRegisterInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "provider",
      "ownership",
      "executablePath",
      "confirmed"
    ],
    "properties": {
      "provider": {
        "$ref": "#/$defs/ManifestProvider"
      },
      "ownership": {
        "enum": [
          "system",
          "custom"
        ]
      },
      "executablePath": {
        "type": "string",
        "minLength": 1,
        "maxLength": 4096,
        "not": {
          "pattern": "[\\u0000-\\u001f\\u007f-\\u009f]"
        },
        "description": "Absolute provider executable on the owning host, not a shell command. The server/Mock also enforce 4096 UTF-8 bytes and native absolute syntax; JSON Schema maxLength counts code points. Provider execution requires this confirmation."
      },
      "confirmed": {
        "const": true
      }
    }
  },
  "RuntimeBinding": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "provider",
      "runtimeId"
    ],
    "properties": {
      "provider": {
        "$ref": "#/$defs/ManifestProvider"
      },
      "runtimeId": {
        "type": "string",
        "pattern": "^[a-f0-9]{32}$"
      }
    }
  },
  "RuntimeBindingsInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "bindings"
    ],
    "properties": {
      "bindings": {
        "type": "array",
        "maxItems": 8,
        "uniqueItems": true,
        "items": {
          "$ref": "#/$defs/RuntimeBinding"
        }
      }
    },
    "description": "Replaces the explicit scope. One binding per provider; provider uniqueness, health and runtime/provider compatibility are checked by the owner."
  },
  "RuntimeBindings": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "bindings",
      "effectiveBindings"
    ],
    "properties": {
      "bindings": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/RuntimeBinding"
        }
      },
      "effectiveBindings": {
        "type": "array",
        "items": {
          "$ref": "#/$defs/RuntimeBinding"
        }
      }
    }
  },
  "NetworkSource": {
    "enum": [
      "node",
      "npm",
      "github",
      "git",
      "browser",
      "valkey",
      "redis",
      "addon",
      "bridge",
      "manager"
    ]
  },
  "NetworkSourcePolicy": {
    "enum": [
      "officialFirst",
      "mirrorFirst",
      "auto",
      "custom"
    ],
    "description": "Orders verified provider sources and configured mirror/custom artifact URLs. Overrides cannot claim official provenance or change trusted digest, size or TLS requirements."
  },
  "NetworkSourceOverride": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "url",
      "kind"
    ],
    "properties": {
      "url": {
        "type": "string",
        "minLength": 1,
        "maxLength": 8192,
        "pattern": "^[Hh][Tt][Tt][Pp][Ss]://[^/?#@\\s]+(?:/[^?#\\s]*)?$",
        "description": "Complete HTTPS artifact URL, no userinfo, query or fragment. Server and Mock also parse the URL and enforce at most 8192 UTF-8 bytes. It is not a URL template or arbitrary RPC target."
      },
      "kind": {
        "enum": [
          "mirror",
          "custom"
        ]
      }
    }
  },
  "ProxyEndpoint": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "url"
    ],
    "properties": {
      "url": {
        "type": "string",
        "minLength": 1,
        "maxLength": 2048,
        "pattern": "^(?:[Hh][Tt][Tt][Pp][Ss]?|[Ss][Oo][Cc][Kk][Ss]5[Hh]?)://[^/?#@]+/?$",
        "description": "HTTP(S)/SOCKS5(h) origin only, no userinfo, query, fragment or path. Server and Mock also parse the URL and enforce at most 2048 UTF-8 bytes."
      },
      "credentialId": {
        "type": [
          "string",
          "null"
        ],
        "minLength": 1,
        "maxLength": 128,
        "pattern": "^[A-Za-z0-9_-]+$",
        "description": "Reference to separately stored credentials, never an inline password. Null/omitted means unauthenticated proxy; an unavailable credential causes a real failure."
      }
    }
  },
  "ProxySettings": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "mode"
    ],
    "properties": {
      "mode": {
        "enum": [
          "auto",
          "system",
          "manual",
          "direct"
        ]
      },
      "endpoint": {
        "anyOf": [
          {
            "$ref": "#/$defs/ProxyEndpoint"
          },
          {
            "type": "null"
          }
        ]
      }
    },
    "allOf": [
      {
        "if": {
          "properties": {
            "mode": {
              "const": "manual"
            }
          },
          "required": [
            "mode"
          ]
        },
        "then": {
          "required": [
            "endpoint"
          ],
          "properties": {
            "endpoint": {
              "$ref": "#/$defs/ProxyEndpoint"
            }
          }
        },
        "else": {
          "properties": {
            "endpoint": {
              "type": "null"
            }
          }
        }
      }
    ]
  },
  "GithubInstallRelay": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "prefix"
    ],
    "properties": {
      "prefix": {
        "type": "string",
        "minLength": 1,
        "maxLength": 2048
      },
      "address": {
        "type": "string",
        "minLength": 2,
        "maxLength": 45,
        "description": "Private IP explicitly bound to the TLS hostname."
      }
    }
  },
  "NetworkSettings": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "proxy",
      "sourcePolicy"
    ],
    "properties": {
      "proxy": {
        "$ref": "#/$defs/ProxySettings"
      },
      "sourcePolicy": {
        "$ref": "#/$defs/NetworkSourcePolicy"
      },
      "sourceProxies": {
        "type": "object",
        "propertyNames": {
          "$ref": "#/$defs/NetworkSource"
        },
        "additionalProperties": {
          "$ref": "#/$defs/ProxySettings"
        },
        "default": {}
      },
      "sourcePolicies": {
        "type": "object",
        "propertyNames": {
          "$ref": "#/$defs/NetworkSource"
        },
        "additionalProperties": {
          "$ref": "#/$defs/NetworkSourcePolicy"
        },
        "default": {}
      },
      "githubInstallRelay": {
        "anyOf": [
          {
            "$ref": "#/$defs/GithubInstallRelay"
          },
          {
            "type": "null"
          }
        ],
        "description": "Local-only manager installation relay. Omit to preserve; null to clear."
      },
      "sourceOverrides": {
        "type": "object",
        "propertyNames": {
          "$ref": "#/$defs/NetworkSource"
        },
        "additionalProperties": {
          "type": "array",
          "maxItems": 8,
          "items": {
            "$ref": "#/$defs/NetworkSourceOverride"
          }
        },
        "default": {},
        "description": "At most eight configured complete artifact URLs per source category; empty lists clear that category. The verified manifest still supplies expected size and digest."
      }
    }
  },
  "NetworkConfiguration": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "manager",
      "runtime"
    ],
    "properties": {
      "manager": {
        "$ref": "#/$defs/NetworkSettings"
      },
      "runtime": {
        "$ref": "#/$defs/NetworkSettings"
      }
    },
    "description": "Manager downloads and robot/runtime process policy are separate. Persisting this object does not mutate system proxy, Git remote/config or npm global configuration."
  },
  "NetworkProbeInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "source"
    ],
    "properties": {
      "source": {
        "$ref": "#/$defs/NetworkSource"
      }
    }
  },
  "NetworkProbeReport": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "source",
      "target",
      "route",
      "status",
      "latencyMs",
      "attempts"
    ],
    "properties": {
      "source": {
        "$ref": "#/$defs/NetworkSource"
      },
      "target": {
        "type": "string"
      },
      "route": {
        "type": "string"
      },
      "status": {
        "type": "integer",
        "minimum": 100,
        "maximum": 599
      },
      "latencyMs": {
        "type": "integer",
        "minimum": 0
      },
      "attempts": {
        "type": "integer",
        "minimum": 1,
        "maximum": 3
      }
    },
    "description": "Only an actual target response, redacted route and measured latency. Open port detection alone is not a successful probe; errors are recorded in task.error."
  },
  "DirectoryGrant": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "path"
    ],
    "properties": {
      "path": {
        "type": "string",
        "minLength": 1,
        "maxLength": 4096
      },
      "writable": {
        "type": "boolean",
        "default": false
      }
    }
  },
  "NetworkEndpoint": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "address",
      "protocol",
      "port"
    ],
    "properties": {
      "address": {
        "type": "string",
        "minLength": 1,
        "maxLength": 45
      },
      "protocol": {
        "enum": [
          "tcp",
          "udp"
        ]
      },
      "port": {
        "type": "integer",
        "minimum": 1,
        "maximum": 65535
      }
    }
  },
  "PortMapping": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "listenAddress",
      "protocol",
      "hostPort",
      "guestPort"
    ],
    "properties": {
      "listenAddress": {
        "type": "string",
        "minLength": 1,
        "maxLength": 45
      },
      "protocol": {
        "enum": [
          "tcp",
          "udp"
        ]
      },
      "hostPort": {
        "type": "integer",
        "minimum": 1,
        "maximum": 65535
      },
      "guestPort": {
        "type": "integer",
        "minimum": 1,
        "maximum": 65535
      }
    }
  },
  "IsolationNetworkPolicy": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "internet",
      "lan",
      "host",
      "inbound"
    ],
    "properties": {
      "internet": {
        "type": "boolean"
      },
      "lan": {
        "type": "array",
        "maxItems": 64,
        "items": {
          "$ref": "#/$defs/NetworkEndpoint"
        }
      },
      "host": {
        "type": "array",
        "maxItems": 64,
        "items": {
          "$ref": "#/$defs/NetworkEndpoint"
        }
      },
      "inbound": {
        "type": "array",
        "maxItems": 32,
        "items": {
          "$ref": "#/$defs/PortMapping"
        }
      }
    }
  },
  "IsolationPolicy": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "mode",
      "network",
      "directories"
    ],
    "properties": {
      "mode": {
        "$ref": "#/$defs/ExecutionMode"
      },
      "network": {
        "$ref": "#/$defs/IsolationNetworkPolicy"
      },
      "directories": {
        "type": "array",
        "maxItems": 32,
        "items": {
          "$ref": "#/$defs/DirectoryGrant"
        }
      }
    }
  },
  "IsolationCapabilities": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "policyVersion",
      "platform",
      "architecture",
      "backend",
      "state",
      "available",
      "requirements",
      "reason",
      "systemChanges",
      "networkDefaults"
    ],
    "properties": {
      "policyVersion": {
        "const": 1
      },
      "platform": {
        "type": "string"
      },
      "architecture": {
        "type": "string"
      },
      "backend": {
        "type": "string"
      },
      "state": {
        "enum": [
          "blocked",
          "available"
        ]
      },
      "available": {
        "type": "boolean"
      },
      "requirements": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "reason": {
        "type": [
          "string",
          "null"
        ]
      },
      "systemChanges": {
        "type": "array",
        "items": {
          "type": "string"
        }
      },
      "networkDefaults": {
        "$ref": "#/$defs/IsolationNetworkPolicy"
      }
    }
  },
  "InstanceIsolation": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "revision",
      "policy",
      "status",
      "capabilities"
    ],
    "properties": {
      "revision": {
        "type": "integer",
        "minimum": 0
      },
      "policy": {
        "$ref": "#/$defs/IsolationPolicy"
      },
      "status": {
        "enum": [
          "normal",
          "blocked",
          "ready"
        ]
      },
      "capabilities": {
        "$ref": "#/$defs/IsolationCapabilities"
      }
    }
  },
  "IsolationInput": {
    "type": "object",
    "additionalProperties": false,
    "required": [
      "revision",
      "policy",
      "confirmed"
    ],
    "properties": {
      "revision": {
        "type": "integer",
        "minimum": 0
      },
      "policy": {
        "$ref": "#/$defs/IsolationPolicy"
      },
      "confirmed": {
        "const": true
      }
    }
  }
};
