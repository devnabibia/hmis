DO $$
BEGIN
  IF to_regclass('public.patients') IS NULL
    OR to_regclass('public.visits') IS NULL
    OR to_regclass('public.users') IS NULL
    OR to_regclass('public.sessions') IS NULL
    OR to_regclass('public.drugs') IS NULL
    OR to_regclass('public.prescriptions') IS NULL
    OR to_regclass('public.charges') IS NULL
    OR to_regclass('public.payments') IS NULL
    OR to_regclass('public.lab_orders') IS NULL
    OR to_regclass('public.appointments') IS NULL
    OR to_regclass('public.beds') IS NULL
    OR to_regclass('public.admissions') IS NULL
    OR to_regclass('public.claims') IS NULL
    OR to_regclass('public.consents') IS NULL
    OR to_regclass('public.nursing_notes') IS NULL
  THEN
    RAISE EXCEPTION 'HMIS schema is incomplete';
  END IF;

  IF NOT EXISTS (SELECT 1 FROM settings WHERE key='consultation_fee' AND cents=50000) THEN
    RAISE EXCEPTION 'consultation fee seed is missing';
  END IF;

  IF (SELECT count(*) FROM drugs) < 1 THEN
    RAISE EXCEPTION 'drug catalogue seed is missing';
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_indexes
    WHERE schemaname='public' AND indexname='one_patient_per_bed'
  ) THEN
    RAISE EXCEPTION 'active bed uniqueness index is missing';
  END IF;
END $$;
