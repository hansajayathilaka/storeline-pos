-- 0037_label_template_default: at most one default label template (F14-FR-003). The
-- repository clears the old default before it sets a new one; this index makes a second
-- default impossible even if a write path forgets to.
CREATE UNIQUE INDEX ux_label_templates_default ON label_templates (is_default) WHERE is_default = 1;
