export function standaloneProjectFields(
    lead: string,
    category: string,
    canManageSchemes: boolean,
    permission: string,
    notification: string,
) {
    return {
        lead_id: lead ? Number(lead) : null,
        category_id: category !== 'none' ? Number(category) : null,
        ...(canManageSchemes && {
            permission_scheme_id: permission ? Number(permission) : null,
            notification_scheme_id: notification !== 'none' ? Number(notification) : null,
        }),
    };
}
