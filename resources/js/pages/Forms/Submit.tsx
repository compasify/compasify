import { Head, Link } from '@inertiajs/react';
import { ArrowLeft } from 'lucide-react';
import { FormRenderer } from '@/components/forms/FormRenderer';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { InternalFormSubmitPageProps } from '@/types/views';

export default function InternalFormSubmit({
    project,
    form,
    issueType,
    metadata,
    submitUrl,
}: InternalFormSubmitPageProps) {
    const { t } = useTranslation();

    return (
        <ProjectLayout project={project} tabs activeTab="forms">
            <Head title={`${project.key} · ${form.title}`} />

            <div className="mx-auto max-w-2xl space-y-4">
                <div>
                    <Button asChild variant="ghost" size="sm" className="gap-1.5 text-xs">
                        <Link href={`/projects/${project.id}/forms`}>
                            <ArrowLeft className="h-3.5 w-3.5" />
                            <span>{t('views.forms.title')}</span>
                        </Link>
                    </Button>
                </div>

                <Card>
                    <CardContent className="p-6">
                        <FormRenderer
                            formTitle={form.title}
                            formDescription={form.description}
                            allowAttachments={form.allow_attachments}
                            confirmationMessage={form.confirmation_message}
                            fieldsConfig={form.fields_config}
                            issueType={issueType}
                            projectInfo={{
                                name: project.name,
                                key: project.key,
                                avatar_color: project.avatar_color,
                            }}
                            channel="internal"
                            submitUrl={submitUrl}
                            metadata={metadata}
                        />
                    </CardContent>
                </Card>
            </div>
        </ProjectLayout>
    );
}
