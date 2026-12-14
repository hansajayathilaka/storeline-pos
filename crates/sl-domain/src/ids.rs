//! Newtype identifiers — one type per table, so ids cannot be mixed up.

/// Defines a newtype around `i64` with the standard derives plus `new`/`get` accessors.
#[macro_export]
macro_rules! id_newtype {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
        pub struct $name(pub i64);

        impl $name {
            pub const fn new(id: i64) -> Self {
                Self(id)
            }

            pub const fn get(self) -> i64 {
                self.0
            }
        }
    };
}

id_newtype!(
    #[doc = "User account id."]
    UserId
);
id_newtype!(
    #[doc = "Role id."]
    RoleId
);
id_newtype!(
    #[doc = "Item id."]
    ItemId
);
id_newtype!(
    #[doc = "Customer id."]
    CustomerId
);
id_newtype!(
    #[doc = "Supplier id."]
    SupplierId
);
id_newtype!(
    #[doc = "Mechanic id."]
    MechanicId
);
id_newtype!(
    #[doc = "Category id."]
    CategoryId
);
id_newtype!(
    #[doc = "Make (part brand) id."]
    MakeId
);
id_newtype!(
    #[doc = "Vehicle brand id."]
    VehicleBrandId
);
id_newtype!(
    #[doc = "Vehicle model id."]
    VehicleModelId
);
id_newtype!(
    #[doc = "Country of origin id."]
    CountryId
);
id_newtype!(
    #[doc = "Bank id."]
    BankId
);
id_newtype!(
    #[doc = "Goods received note id."]
    GrnId
);
id_newtype!(
    #[doc = "Sales invoice id."]
    SalesInvoiceId
);
id_newtype!(
    #[doc = "Stock movement id."]
    StockMovementId
);
id_newtype!(
    #[doc = "Cost layer id."]
    CostLayerId
);
id_newtype!(
    #[doc = "Printer profile id."]
    PrinterProfileId
);
id_newtype!(
    #[doc = "Label template id."]
    LabelTemplateId
);
id_newtype!(
    #[doc = "Label job id."]
    LabelJobId
);
