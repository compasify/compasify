use laravel::config::Section;

/// Modules outside issue tracking and documents. They stay off unless an installation asks for them.
#[derive(Debug, Clone, Section)]
pub struct ModulesConfig {
    #[env("OPTIONAL_MODULES", separator = ",")]
    pub enabled: Vec<String>,
}

impl ModulesConfig {
    pub fn is_enabled(&self, module: &str) -> bool {
        self.enabled.iter().any(|name| name.trim() == module)
    }
}

/// Names the optional module a request path belongs to, for web and API addresses alike.
pub fn optional_module(path: &str) -> Option<&'static str> {
    let path = path.strip_prefix("/api/v1").unwrap_or(path);
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match segments.as_slice() {
        ["crm" | "customer-accounts", ..] => Some("crm"),
        ["goals", ..] | ["projects", _, "goals", ..] => Some("goals"),
        [
            "resource-planner" | "resource-bookings" | "job-roles" | "placeholder-users",
            ..,
        ]
        | ["projects", _, "capacity", ..] => Some("resources"),
        ["portfolio", "financials", ..] | ["projects", _, "financials" | "rate-cards" | "budgets", ..] => {
            Some("financials")
        }
        ["blueprints", ..]
        | ["admin", "governance-bundles", ..]
        | [
            "projects",
            _,
            "governance" | "lifecycles" | "raid" | "meetings" | "vsa-dora",
            ..,
        ] => Some("governance"),
        ["public", "boards", ..] | ["projects", _, "discovery" | "public-boards", ..] => Some("discovery"),
        ["mission-control", ..] | ["projects", _, "health" | "hill-chart" | "checkins", ..] => Some("health"),
        ["portal" | "cmdb", ..] | ["projects", _, "service-portals" | "sla-policies", ..] => Some("service-desk"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_module_behind_web_and_api_paths() {
        assert_eq!(optional_module("/crm/deals/4"), Some("crm"));
        assert_eq!(optional_module("/projects/7/goals"), Some("goals"));
        assert_eq!(optional_module("/api/v1/goals/2/key-results"), Some("goals"));
        assert_eq!(optional_module("/projects/7/governance"), Some("governance"));
        assert_eq!(optional_module("/portal/help"), Some("service-desk"));
    }

    #[test]
    fn leaves_issues_documents_and_timesheets_alone() {
        for path in [
            "/",
            "/projects/7/board",
            "/projects/7/docs/goals",
            "/docs/9",
            "/timesheets",
            "/projects/goals",
            "/api/v1/projects/7/issues",
        ] {
            assert_eq!(optional_module(path), None, "{path}");
        }
    }
}
