use flate2::{Compression, GzBuilder};
use prost::Message;
use std::io::Write;

#[derive(Clone, PartialEq, Message)]
struct Profile {
    #[prost(message, repeated, tag = "1")]
    sample_type: Vec<ValueType>,
    #[prost(message, repeated, tag = "2")]
    sample: Vec<Sample>,
    #[prost(message, repeated, tag = "4")]
    location: Vec<Location>,
    #[prost(message, repeated, tag = "5")]
    function: Vec<Function>,
    #[prost(string, repeated, tag = "6")]
    string_table: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
struct ValueType {
    #[prost(int64, tag = "1")]
    r#type: i64,
}

#[derive(Clone, PartialEq, Message)]
struct Sample {
    #[prost(uint64, repeated, tag = "1")]
    location_id: Vec<u64>,
    #[prost(int64, repeated, tag = "2")]
    value: Vec<i64>,
}

#[derive(Clone, PartialEq, Message)]
struct Location {
    #[prost(uint64, tag = "1")]
    id: u64,
    #[prost(message, repeated, tag = "4")]
    line: Vec<Line>,
}

#[derive(Clone, PartialEq, Message)]
struct Line {
    #[prost(uint64, tag = "1")]
    function_id: u64,
    #[prost(int64, tag = "2")]
    line: i64,
}

#[derive(Clone, PartialEq, Message)]
struct Function {
    #[prost(uint64, tag = "1")]
    id: u64,
    #[prost(int64, tag = "2")]
    name: i64,
    #[prost(int64, tag = "3")]
    system_name: i64,
    #[prost(int64, tag = "4")]
    filename: i64,
    #[prost(int64, tag = "5")]
    start_line: i64,
}

fn intern(table: &mut Vec<String>, value: &str) -> i64 {
    if let Some(index) = table.iter().position(|entry| entry == value) {
        return index as i64;
    }
    table.push(value.to_string());
    (table.len() - 1) as i64
}

fn encode(profile: &Profile) -> Vec<u8> {
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), Compression::default());
    encoder
        .write_all(&profile.encode_to_vec())
        .expect("write gzip pprof fixture");
    encoder.finish().expect("finish gzip pprof fixture")
}

struct FixtureBuilder {
    profile: Profile,
}

impl FixtureBuilder {
    fn new() -> Self {
        let mut strings = vec![String::new()];
        let samples = intern(&mut strings, "samples");
        let count = intern(&mut strings, "count");
        Self {
            profile: Profile {
                sample_type: vec![ValueType { r#type: samples }, ValueType { r#type: count }],
                sample: Vec::new(),
                location: Vec::new(),
                function: Vec::new(),
                string_table: strings,
            },
        }
    }

    fn function(
        &mut self,
        id: u64,
        name: &str,
        system_name: &str,
        filename: &str,
        line: i64,
    ) -> &mut Self {
        let name = intern(&mut self.profile.string_table, name);
        let system_name = intern(&mut self.profile.string_table, system_name);
        let filename = intern(&mut self.profile.string_table, filename);
        self.profile.function.push(Function {
            id,
            name,
            system_name,
            filename,
            start_line: line,
        });
        self
    }

    fn location(&mut self, id: u64, function_id: u64, line: i64) -> &mut Self {
        self.profile.location.push(Location {
            id,
            line: vec![Line { function_id, line }],
        });
        self
    }

    fn sample(&mut self, locations: &[u64], weight: i64) -> &mut Self {
        self.profile.sample.push(Sample {
            location_id: locations.to_vec(),
            value: vec![weight, weight],
        });
        self
    }

    fn finish(self) -> Vec<u8> {
        encode(&self.profile)
    }
}

fn shared_functions(builder: &mut FixtureBuilder) {
    builder
        .function(1, "main", "App.main", "orders-service/src/main.py", 1)
        .function(
            2,
            "create_order",
            "OrderService.create_order",
            "orders-service/src/orders.py",
            12,
        )
        .function(
            3,
            "charge_card",
            "BillingService.charge_card",
            "billing-service/src/billing.py",
            10,
        )
        .function(
            4,
            "reserve_stock",
            "InventoryService.reserve_stock",
            "inventory-service/src/inventory.py",
            8,
        )
        .function(
            5,
            "test_create_order",
            "TestOrders.test_create_order",
            "tests/test_orders.py",
            1,
        );
    builder
        .location(101, 1, 1)
        .location(102, 2, 12)
        .location(103, 3, 10)
        .location(104, 4, 8)
        .location(105, 5, 1);
}

pub fn base_bytes() -> Vec<u8> {
    let mut builder = FixtureBuilder::new();
    shared_functions(&mut builder);
    builder
        .sample(&[103, 102, 101], 600)
        .sample(&[102, 101], 100)
        .sample(&[104, 101], 80);
    builder.finish()
}

pub fn target_bytes() -> Vec<u8> {
    let mut builder = FixtureBuilder::new();
    shared_functions(&mut builder);
    builder
        .sample(&[104, 102, 101], 700)
        .sample(&[103, 102, 101], 60)
        .sample(&[102, 101], 100)
        .sample(&[104, 101], 80)
        .sample(&[105, 101], 20);
    builder.finish()
}
