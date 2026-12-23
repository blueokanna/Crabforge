//! A fresh, import-free Wasm instance for each routing decision.
use super::{Job, Seat, valid_name};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonSerialize, Value};
use wasmi::{
    Config, EnforcedLimits, Engine, Instance, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder,
};

const MAX_MODULE: usize = 512 * 1024;
const INPUT_LIMIT: usize = 256 * 1024;
const OUTPUT_LIMIT: usize = 16 * 1024;
const FUEL: u64 = 4_000_000;
const ORDER_PREFIX: &str = "crabforge_order_";
type OrderParameters = (i32, i32, i32, i32);

#[derive(NsonSerialize)]
struct Input<'a> {
    pool: &'a str,
    seats: &'a [Seat],
    options: &'a Value,
}

pub(super) struct Program {
    engine: Engine,
    module: Module,
}

impl Program {
    pub(super) fn load(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= MAX_MODULE, "Wasm module exceeds 512 KiB");
        ensure!(bytes.starts_with(b"\0asm"), "expected a binary Wasm module");
        let mut config = Config::default();
        config
            .consume_fuel(true)
            .wasm_multi_memory(false)
            .wasm_custom_page_sizes(false)
            .enforced_limits(EnforcedLimits::strict())
            .set_max_stack_height(128 * 1024);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes).context("invalid Wasm routing module")?;
        ensure!(
            module.imports().next().is_none(),
            "Wasm routing modules cannot import functions or resources"
        );
        Ok(Self { engine, module })
    }

    fn instance(&self) -> Result<(Store<StoreLimits>, Instance, Memory)> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(8 * 1024 * 1024)
            .table_elements(4096)
            .instances(1)
            .tables(1)
            .memories(1)
            .build();
        let mut store = Store::new(&self.engine, limits);
        store.limiter(|limits| limits);
        store.set_fuel(FUEL)?;
        let instance = Linker::new(&self.engine)
            .instantiate_and_start(&mut store, &self.module)
            .context("could not start Wasm routing module")?;
        let memory = instance
            .get_memory(&store, "memory")
            .context("Wasm module must export its memory")?;
        let abi = instance.get_typed_func::<(), i32>(&store, "crabforge_abi_version")?;
        ensure!(
            abi.call(&mut store, ())? == 1,
            "unsupported Wasm routing ABI"
        );
        Ok((store, instance, memory))
    }

    pub(super) fn inspect(&self) -> Result<Vec<String>> {
        let (store, instance, _) = self.instance()?;
        instance.get_typed_func::<i32, i32>(&store, "crabforge_alloc")?;
        let mut names = Vec::new();
        for export in self.module.exports() {
            let Some(name) = export.name().strip_prefix(ORDER_PREFIX) else {
                continue;
            };
            ensure!(
                names.len() < 128 && valid_name(name),
                "invalid or excessive Wasm strategies"
            );
            instance.get_typed_func::<OrderParameters, i32>(&store, export.name())?;
            names.push(name.to_owned());
        }
        ensure!(!names.is_empty(), "Wasm module exports no routing strategy");
        names.sort_unstable();
        Ok(names)
    }

    pub(super) fn order(&self, job: &Job, options: &Value) -> Result<Vec<usize>> {
        let input = nextjson::to_vec(&Input {
            pool: &job.pool,
            seats: &job.seats,
            options,
        })
        .map_err(anyhow::Error::msg)?;
        ensure!(input.len() <= INPUT_LIMIT, "Wasm routing input too large");
        let (mut store, instance, memory) = self.instance()?;
        let allocate = instance.get_typed_func::<i32, i32>(&store, "crabforge_alloc")?;
        let pointer = allocate.call(&mut store, (input.len() + OUTPUT_LIMIT) as i32)?;
        let start = usize::try_from(pointer)?;
        let output = start
            .checked_add(input.len())
            .context("Wasm input address overflow")?;
        let end = output
            .checked_add(OUTPUT_LIMIT)
            .context("Wasm output address overflow")?;
        ensure!(
            end <= memory.data_size(&store),
            "Wasm routing allocation outside memory"
        );
        memory.write(&mut store, start, &input)?;
        let order = instance.get_typed_func::<OrderParameters, i32>(
            &store,
            &format!("{ORDER_PREFIX}{}", job.name),
        )?;
        let size = usize::try_from(order.call(
            &mut store,
            (
                pointer,
                input.len() as i32,
                output as i32,
                OUTPUT_LIMIT as i32,
            ),
        )?)?;
        ensure!(
            (1..=OUTPUT_LIMIT).contains(&size),
            "invalid Wasm routing output length"
        );
        let ids: Vec<usize> = nextjson::from_slice(&memory.data(&store)[output..output + size])
            .map_err(anyhow::Error::msg)?;
        let count = job.seats.len();
        ensure!(
            ids.len() == count,
            "Wasm strategy must return one index per candidate"
        );
        let mut seen = vec![false; count];
        ensure!(
            ids.iter().all(|&index| seen
                .get_mut(index)
                .is_some_and(|entry| !std::mem::replace(entry, true))),
            "invalid Wasm candidate permutation"
        );
        Ok(ids)
    }
}
