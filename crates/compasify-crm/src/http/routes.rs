//! Web routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::prelude::*;

use crate::http::handlers::crm;

/// Contacts, leads, products, deals and activities. Mount inside the group that blocks guests.
pub fn workspace(route: &mut Router) {
    // Opt-In CRM & Zero-Friction Sales-to-Delivery Pipeline
    route.get("/crm", crm::index);
    route.patch("/crm/settings", crm::update_settings);
    route.post("/crm/contacts", crm::store_contact);
    route.post("/crm/leads", crm::store_lead);
    route.post("/crm/leads/{crm_lead}/convert", crm::convert_lead);
    route.post("/crm/products", crm::store_product);
    route.post("/crm/deals", crm::store_deal);
    route.patch("/crm/deals/{crm_deal}", crm::update_deal);
    route.post("/crm/deals/{crm_deal}/line-items", crm::store_line_item);
    route.post("/crm/activities", crm::store_activity);
    route.post("/crm/activities/{crm_activity}/complete", crm::complete_activity);
    route.post("/crm/deals/{crm_deal}/smart-doc", crm::generate_smart_doc);
    route.post("/crm/deals/{crm_deal}/win", crm::win_deal);
}
